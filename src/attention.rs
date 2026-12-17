//! In-memory only. One authoritative record per source, never per placement.
use crate::board::{AppTile, BadgeMode, FolderTile};
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttentionState {
    Unknown,
    Clear,
    Attention,
    Count(u32),
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AttentionKey {
    pub provider: String,
    pub binding_id: String,
    pub subject_id: String,
}
#[derive(Clone, Copy)]
pub struct AttentionRecord {
    pub state: AttentionState,
    pub checked_at: Instant,
    pub expires_at: Instant,
    pub disclosure_allowed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Dot,
    Count(u32),
}
impl Mark {
    pub fn text(self) -> Option<String> {
        match self {
            Self::Dot => None,
            Self::Count(n) => Some(if n > 99 { "99+".into() } else { n.to_string() }),
        }
    }
    pub fn describe(self, name: &str) -> String {
        match self {
            Self::Dot => format!("{name}, unread items"),
            Self::Count(1) => format!("{name}, 1 unread item"),
            Self::Count(n) => format!("{name}, {n} unread items"),
        }
    }
}
#[derive(Default)]
pub struct Attention {
    mail: HashMap<String, AttentionKey>,
    todo_files: HashMap<String, [u32; 3]>,
    records: HashMap<AttentionKey, AttentionRecord>,
}
impl Attention {
    pub fn todo_source(&mut self, id: &str, file: [u32; 3]) {
        self.todo_files.insert(id.into(), file);
    }
    pub fn remove(&mut self, provider: &str, id: &str) {
        if provider == "ToDo" {
            self.todo_files.remove(id);
        }
        if provider == "Mail"
            && let Some(key) = self.mail.remove(id)
        {
            if !self.mail.values().any(|k| k == &key) {
                self.records.remove(&key);
            }
            return;
        }
        self.records
            .retain(|k, _| k.provider != provider || k.binding_id != id);
    }
    pub fn inbox(&mut self, binding: &str, account: &str, record: AttentionRecord) {
        let key = AttentionKey {
            provider: "Mail".into(),
            binding_id: account.into(),
            subject_id: "inbox".into(),
        };
        self.mail.insert(binding.into(), key.clone());
        self.publish(key, record)
    }
    pub fn publish(&mut self, key: AttentionKey, record: AttentionRecord) {
        if self
            .records
            .get(&key)
            .is_none_or(|old| old.checked_at <= record.checked_at)
        {
            self.records.insert(key, record);
        }
    }
    pub fn expire(&mut self, now: Instant) -> bool {
        let mut dirty = false;
        for r in self.records.values_mut() {
            if r.expires_at <= now && r.state != AttentionState::Unknown {
                r.state = AttentionState::Unknown;
                dirty = true
            }
        }
        dirty
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.records
            .values()
            .filter(|r| r.state != AttentionState::Unknown)
            .map(|r| r.expires_at)
            .min()
    }
    fn eligible(&self, a: &AppTile, now: Instant) -> impl Iterator<Item = (&AttentionKey, Mark)> {
        self.records.iter().filter_map(move |(key, r)| {
            if a.live_disabled
                || !r.disclosure_allowed
                || now < r.checked_at
                || now >= r.expires_at
                || a.badge_mode == BadgeMode::Hidden
                || !a.adapter.parts().is_some_and(|(provider, id)| {
                    if provider == "Mail"
                        && let Some(mapped) = self.mail.get(id)
                    {
                        return key == mapped;
                    }
                    provider == key.provider && id == key.binding_id
                })
            {
                return None;
            }
            let mark = match r.state {
                AttentionState::Unknown | AttentionState::Clear | AttentionState::Count(0) => {
                    return None;
                }
                AttentionState::Count(n) if a.badge_mode == BadgeMode::Count => Mark::Count(n),
                _ => Mark::Dot,
            };
            Some((key, mark))
        })
    }
    pub fn mark(&self, a: &AppTile, now: Instant) -> Option<Mark> {
        let mut active = self.eligible(a, now);
        let first = active.next()?.1;
        Some(if active.next().is_none() {
            first
        } else {
            Mark::Dot
        })
    }
    pub fn distinct(&self, f: &FolderTile, now: Instant) -> usize {
        #[derive(Hash, PartialEq, Eq)]
        enum Source<'a> {
            Export(&'a [u32; 3], &'a str),
            Binding(&'a AttentionKey),
        }
        f.children
            .iter()
            .flat_map(|a| self.eligible(a, now))
            // Independent title grants can point at the same exported view.
            // Deduplicate only at the folder boundary, never share a payload.
            .map(|(key, _)| match self.todo_files.get(&key.binding_id) {
                Some(file) if key.provider == "ToDo" => Source::Export(file, &key.subject_id),
                _ => Source::Binding(key),
            })
            .collect::<HashSet<_>>()
            .len()
    }
    pub fn folder(&self, f: &FolderTile, now: Instant) -> Option<Mark> {
        (self.distinct(f, now) > 0).then_some(Mark::Dot)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{AdapterBinding, Placement, TileSize};
    use std::time::Duration;
    fn mail(id: &str) -> AppTile {
        let mut a = AppTile::plain("abcd".into(), 0);
        a.adapter = AdapterBinding::Mail(id.into());
        a
    }
    fn key(id: &str) -> AttentionKey {
        AttentionKey {
            provider: "Mail".into(),
            binding_id: id.into(),
            subject_id: "inbox".into(),
        }
    }
    #[test]
    fn only_authoritative_and_current() {
        let mut feed = Attention::default();
        let mut a = mail("one");
        let now = Instant::now();
        let end = now + Duration::from_secs(3);
        let mut record = AttentionRecord {
            state: AttentionState::Count(128),
            checked_at: now,
            expires_at: end,
            disclosure_allowed: true,
        };
        feed.publish(key("one"), record);
        assert_eq!(feed.mark(&a, now), Some(Mark::Dot));
        a.badge_mode = BadgeMode::Count;
        assert_eq!(
            feed.mark(&a, now).unwrap().describe("Mail"),
            "Mail, 128 unread items"
        );
        assert_eq!(feed.mark(&a, now).unwrap().text().unwrap(), "99+");
        for n in [1, 99] {
            assert_eq!(Mark::Count(n).text().unwrap(), n.to_string());
        }
        assert!(feed.mark(&a, end).is_none());
        assert!(feed.mark(&a, now - Duration::from_secs(1)).is_none());
        record.disclosure_allowed = false;
        feed.publish(key("one"), record);
        assert!(feed.mark(&a, now).is_none());
        record.disclosure_allowed = true;
        for state in [
            AttentionState::Unknown,
            AttentionState::Clear,
            AttentionState::Count(0),
        ] {
            record.state = state;
            feed.publish(key("one"), record);
            assert!(feed.mark(&a, now).is_none());
        }
    }
    #[test]
    fn folder_uses_distinct_keys() {
        let now = Instant::now();
        let mut feed = Attention::default();
        let mut f = FolderTile {
            color: Default::default(),
            layout: Placement {
                size: TileSize::Medium,
                order: 0,
                anchor: (0, 0),
                instance_id: "folder".into(),
            },
            label: "Design".into(),
            children: vec![mail("first"), mail("duplicate"), mail("work")],
            last_focused_child: None,
        };
        let r = AttentionRecord {
            state: AttentionState::Attention,
            checked_at: now,
            expires_at: now + Duration::from_secs(1),
            disclosure_allowed: true,
        };
        feed.inbox("first", "a", r);
        feed.inbox("duplicate", "a", r);
        assert_eq!(feed.distinct(&f, now), 1);
        feed.inbox("work", "b", r);
        assert_eq!(feed.distinct(&f, now), 2);
        f.children[2].badge_mode = BadgeMode::Hidden;
        assert_eq!(feed.distinct(&f, now), 1);
        f.children[2].badge_mode = BadgeMode::Count;
        for (id, mark) in [("a", Some(Mark::Dot)), ("b", None)] {
            feed.publish(
                key(id),
                AttentionRecord {
                    state: AttentionState::Clear,
                    ..r
                },
            );
            assert_eq!(feed.folder(&f, now), mark);
        }
    }
}
