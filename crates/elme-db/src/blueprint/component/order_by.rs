use crate::blueprint::{ColumnName, component::Component};

use sqlx::{AssertSqlSafe, Database, QueryBuilder, SqlSafeStr, SqlStr};

// !- SortOrder

/// Column sort order
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "schemars0_9", derive(schemars0_9::JsonSchema))]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "schemars0_9", schemars(inline, crate = "schemars0_9"))]
pub enum SortOrder {
    Asc,
    Desc,
}
impl SortOrder {
    #[must_use]
    pub fn sql(&self) -> &'static str {
        match self {
            Self::Asc => "ASC",
            Self::Desc => "DESC",
        }
    }
}

// !- Column + SortOrder

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ColumnOrder {
    pub column: ColumnName,
    pub order: SortOrder,
}
impl ColumnOrder {
    pub fn new(column: impl Into<ColumnName>, order: SortOrder) -> Self {
        Self {
            column: column.into(),
            order,
        }
    }
    #[must_use]
    pub fn as_sql(&self) -> SqlStr {
        let sql = format!("\"{}\" {}", self.column, self.order.sql());
        AssertSqlSafe(sql).into_sql_str()
    }
    #[must_use]
    pub fn into_sql(self) -> SqlStr {
        self.as_sql()
    }
}
impl<C: Into<ColumnName>> From<(C, SortOrder)> for ColumnOrder {
    fn from((column, order): (C, SortOrder)) -> Self {
        Self::new(column, order)
    }
}

// !- Column + SortOrder list

#[derive(Debug, Clone, Default)]
pub struct OrderBy {
    columns: Vec<ColumnOrder>,
}
impl OrderBy {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn iter(&self) -> std::slice::Iter<'_, ColumnOrder> {
        self.columns.iter()
    }
    #[must_use]
    pub fn inner(&self) -> &Vec<ColumnOrder> {
        &self.columns
    }
    pub fn inner_mut(&mut self) -> &mut Vec<ColumnOrder> {
        &mut self.columns
    }
    #[must_use]
    pub fn into_inner(self) -> Vec<ColumnOrder> {
        self.columns
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.columns.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// Appends the provided sorting rule.
    ///
    /// This does ***not*** clear existing rules
    pub fn push(&mut self, column: impl Into<ColumnName>, order: SortOrder) {
        self.columns.push((column, order).into());
    }
}
impl<T: Into<ColumnOrder>> FromIterator<T> for OrderBy {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self {
            columns: iter.into_iter().map(Into::into).collect(),
        }
    }
}
impl IntoIterator for OrderBy {
    type Item = ColumnOrder;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.columns.into_iter()
    }
}
impl<'a> IntoIterator for &'a OrderBy {
    type Item = &'a ColumnOrder;
    type IntoIter = std::slice::Iter<'a, ColumnOrder>;

    fn into_iter(self) -> Self::IntoIter {
        self.columns.iter()
    }
}
impl<T: Into<ColumnOrder>> From<Vec<T>> for OrderBy {
    fn from(orders: Vec<T>) -> Self {
        Self::from_iter(orders)
    }
}
impl<T: Into<ColumnOrder>> From<T> for OrderBy {
    fn from(order: T) -> Self {
        Self {
            columns: vec![order.into()],
        }
    }
}
impl<DB: Database> Component<DB> for OrderBy {
    type Context = ();

    fn assemble(self, qb: &mut QueryBuilder<DB>) {
        if self.is_empty() {
            return;
        }
        qb.push("\nORDER BY\n    ");
        let columns = self.columns
            .into_iter()
            .map(ColumnOrder::into_sql)
            .collect::<Vec<_>>()
            .join(",\n    ");
        qb.push(columns);
    }
}
