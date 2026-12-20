use super::Component;

use sqlx::{Database, QueryBuilder};

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
#[must_use = "Limits do nothing unless assemnbled"]
pub struct Limit {
    count: Option<usize>,
}
impl Limit {
    pub fn new(limit: Option<usize>) -> Self {
        Self { count: limit }
    }
    #[must_use]
    pub fn limit(&self) -> Option<usize> {
        self.count
    }
    pub fn set_limit(&mut self, limit: Option<usize>) {
        self.count = limit;
    }
    #[must_use]
    pub fn is_present(&self) -> bool {
        self.count.is_some()
    }
}
impl<DB: Database> Component<DB> for Limit {
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        if let Some(count) = self.count {
            qb.push(format_args!("\nLIMIT {count}"));
        }
    }
}
