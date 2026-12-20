use super::Component;
use crate::blueprint::util::{ColumnName, ColumnNames};

use sqlx::{AssertSqlSafe, Database, QueryBuilder, SqlSafeStr, SqlStr};

#[derive(Debug, Clone, Default)]
#[must_use = "Columns do nothing unless assemnbled"]
pub enum Columns {
    #[default]
    All,
    Subset(ColumnNames),
}
impl Columns {
    #[must_use]
    pub fn sql(&self) -> SqlStr {
        match self {
            Self::All => {
                SqlStr::from_static("*")
            }
            Self::Subset(columns) => {
                let sql_string = Vec::from_iter(columns
                    .iter()
                    .map(ColumnName::quoted)
                ).join(", ");
                AssertSqlSafe(sql_string).into_sql_str()
            }
        }
    }
}
impl<DB: Database> Component<DB> for Columns {
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        let sql = self.sql();
        qb.push(sql.as_str());
    }
}
impl<T: Into<ColumnNames>> From<T> for Columns {
    fn from(cols: T) -> Self {
        Self::Subset(cols.into())
    }
}
