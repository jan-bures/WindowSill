// Read-only local SystemIndex queries. Caller text goes only through the Windows query parser.
static wstring scope_clause(){
    std::set<wstring> roots;
    for(auto id:{&FOLDERID_Profile,&FOLDERID_Desktop,&FOLDERID_Documents,&FOLDERID_Downloads}){
        auto path=known(*id);
        if(local(path)==INVALID_FILE_ATTRIBUTES)continue;
        std::replace(path.begin(),path.end(),L'\\',L'/');
        size_t pos=0;
        while((pos=path.find(L'\'',pos))!=wstring::npos){path.insert(pos,L"'");pos+=2;}
        roots.insert(L"SCOPE='file:"+path+L"/'");
    }
    if(roots.empty())return {};
    wstring restriction=L" AND (";
    for(auto& r:roots){
        if(restriction.back()!=L'(')restriction+=L" OR ";
        restriction+=r;
    }
    return restriction+L")";
}

static int file_kind(const wstring& path){
    if(!in_profile(path))return 0;
    auto attr=local(path);
    if(attr==INVALID_FILE_ATTRIBUTES || (attr&(FILE_ATTRIBUTE_HIDDEN|FILE_ATTRIBUTE_SYSTEM)))return 0;
    if(attr&FILE_ATTRIBUTE_DIRECTORY)return 2;
    // Passive documents only. Never activate a shortcut, script, program, URL or unknown handler.
    auto ext=PathFindExtensionW(path.c_str());
    for(auto allowed:{L".txt",L".pdf",L".md",L".rtf",L".docx",L".xlsx",L".pptx",L".csv",L".odt",L".ods",L".odp",
                      L".png",L".jpg",L".jpeg",L".webp",L".bmp",L".gif",L".tif",L".tiff",L".heic",
                      L".wav",L".flac",L".mp3",L".m4a",L".mp4",L".mkv",L".mov",L".avi",L".log",L".json",
                      L".rs",L".cs",L".cpp",L".c",L".h",L".hpp",L".toml",L".yaml",L".yml",L".tsv",
                      L".ini",L".css",L".glsl",L".hlsl",L".shader",L".xml",L".tex",L".epub",L".webm"})
        if(!_wcsicmp(ext,allowed))return 1;
    return 0;
}
extern "C" int fm_open(const wchar_t* value,int mode) noexcept try{
    Apartment com;
    if(FAILED(com.hr))return 0;
    wstring path=value;
    auto kind=file_kind(path);
    if(!kind)return 0;
    if(mode==2){ // Resolve the normal open association without starting a user's document viewer.
        wchar_t handler[32768]={};
        DWORD n=32768;
        return kind==1 && SUCCEEDED(AssocQueryStringW(ASSOCF_NONE,ASSOCSTR_EXECUTABLE,PathFindExtensionW(value),L"open",handler,&n)) && n>1;
    }
    if(mode==1){
        auto parent=path.substr(0,path.find_last_of(L'\\'));
        return local(parent)!=INVALID_FILE_ATTRIBUTES && reveal(path);
    }
    return mode==0 && execute(3,path);
}catch(...){return 0;}

// Bind one UTF-16 column. Use a single bounded batch to avoid retaining OLE DB row handles.
static HRESULT read_rows(IRowset* rows,Row emit,void* context){
    struct Record{DBSTATUS status;DBLENGTH length;wchar_t path[4096];};
    DBBINDING bind{};
    bind.iOrdinal=1;
    bind.obStatus=offsetof(Record,status);bind.obLength=offsetof(Record,length);bind.obValue=offsetof(Record,path);
    bind.dwPart=DBPART_STATUS|DBPART_LENGTH|DBPART_VALUE;
    bind.dwMemOwner=DBMEMOWNER_CLIENTOWNED;bind.eParamIO=DBPARAMIO_NOTPARAM;
    bind.cbMaxLen=sizeof(Record::path);bind.wType=DBTYPE_WSTR;
    ComPtr<IAccessor> accessor;
    HRESULT hr=rows->QueryInterface(IID_PPV_ARGS(&accessor));
    if(FAILED(hr))return hr;
    HACCESSOR handle=0;
    DBBINDSTATUS status{};
    hr=accessor->CreateAccessor(DBACCESSOR_ROWDATA,1,&bind,sizeof(Record),&handle,&status);
    if(FAILED(hr))return hr;
    HROW* batch=nullptr;
    DBCOUNTITEM count=0;
    hr=rows->GetNextRows(DB_NULL_HCHAPTER,0,48,&count,&batch);
    if(SUCCEEDED(hr)){
        for(DBCOUNTITEM i=0;i<count;i++){
            Record rec{};
            if(FAILED(rows->GetData(batch[i],handle,&rec))||rec.status!=DBSTATUS_S_OK||rec.length>=sizeof(rec.path))continue;
            int kind=file_kind(rec.path);
            if(kind)emit(context,kind,rec.path,L"",L"");
        }
        if(count)rows->ReleaseRows(count,batch,nullptr,nullptr,nullptr);
    }
    CoTaskMemFree(batch);
    accessor->ReleaseAccessor(handle,nullptr);
    return hr;
}
// Query-only access. Avoid asking COM to start a stopped indexer.
static bool search_running(){
    auto scm=OpenSCManagerW(nullptr,nullptr,SC_MANAGER_CONNECT);
    if(!scm)return false;
    auto service=OpenServiceW(scm,L"WSearch",SERVICE_QUERY_STATUS);
    CloseServiceHandle(scm);
    if(!service)return false;
    SERVICE_STATUS status{};
    bool up=QueryServiceStatus(service,&status) && status.dwCurrentState==SERVICE_RUNNING;
    CloseServiceHandle(service);
    return up;
}
#define CHECK(call) do{HRESULT result=(call);if(FAILED(result))return result;}while(false)
extern "C" int fm_search(const wchar_t* terms,Row emit,void* context) noexcept try{
    Apartment com;
    CHECK(com.hr);
    if(!search_running())return HRESULT_FROM_WIN32(ERROR_SERVICE_NOT_ACTIVE);
    if(!terms||!*terms||wcslen(terms)>256)return E_INVALIDARG;
    auto restrictions=scope_clause();
    if(restrictions.empty())return E_ACCESSDENIED;
    ComPtr<ISearchManager> manager;
    ComPtr<ISearchCatalogManager> catalog;
    ComPtr<ISearchQueryHelper> helper;
    CHECK(CoCreateInstance(__uuidof(CSearchManager),nullptr,CLSCTX_LOCAL_SERVER,IID_PPV_ARGS(&manager)));
    CHECK(manager->GetCatalog(L"SystemIndex",&catalog));
    CHECK(catalog->GetQueryHelper(&helper));
    CHECK(helper->put_QuerySyntax(SEARCH_NO_QUERY_SYNTAX));
    CHECK(helper->put_QueryTermExpansion(SEARCH_TERM_PREFIX_ALL));
    CHECK(helper->put_QuerySelectColumns(L"System.ItemPathDisplay"));
    CHECK(helper->put_QueryContentProperties(L"System.FileName,System.Search.Contents"));
    CHECK(helper->put_QueryWhereRestrictions(restrictions.c_str()));
    CHECK(helper->put_QueryMaxResults(48));
    Mem sql,connection;
    CHECK(helper->GenerateSQLFromUserQuery(terms,&sql.p));
    CHECK(helper->get_ConnectionString(&connection.p));
    ComPtr<IDataInitialize> init;
    CHECK(CoCreateInstance(CLSID_MSDAINITIALIZE,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&init)));
    ComPtr<IDBInitialize> db;
    CHECK(init->GetDataSource(nullptr,CLSCTX_INPROC_SERVER,connection.p,IID_IDBInitialize,reinterpret_cast<IUnknown**>(db.GetAddressOf())));
    CHECK(db->Initialize());
    ComPtr<IDBCreateSession> factory;
    CHECK(db.As(&factory));
    ComPtr<IDBCreateCommand> session;
    CHECK(factory->CreateSession(nullptr,IID_IDBCreateCommand,reinterpret_cast<IUnknown**>(session.GetAddressOf())));
    ComPtr<ICommandText> cmd;
    CHECK(session->CreateCommand(nullptr,IID_ICommandText,reinterpret_cast<IUnknown**>(cmd.GetAddressOf())));
    CHECK(cmd->SetCommandText(DBGUID_DEFAULT,sql.p));
    ComPtr<IRowset> rows;
    CHECK(cmd->Execute(nullptr,IID_IRowset,nullptr,nullptr,reinterpret_cast<IUnknown**>(rows.GetAddressOf())));
    return read_rows(rows.Get(),emit,context);
}catch(...){return E_FAIL;}
#undef CHECK


// Read-only diagnostics for the private verification report.
extern "C" int fm_index_status(long* counts) noexcept try{
    Apartment com;
    if(FAILED(com.hr))return -1;
    ComPtr<ISearchManager> manager;
    ComPtr<ISearchCatalogManager> catalog;
    if(!search_running())return -1;
    CatalogStatus status{};
    CatalogPausedReason reason{};
    if(FAILED(CoCreateInstance(__uuidof(CSearchManager),nullptr,CLSCTX_LOCAL_SERVER,IID_PPV_ARGS(&manager)))||
       FAILED(manager->GetCatalog(L"SystemIndex",&catalog))||FAILED(catalog->GetCatalogStatus(&status,&reason)))return -1;
    catalog->NumberOfItemsToIndex(counts,counts+1,counts+2);
    return status+100*reason;
}catch(...){return -1;}
