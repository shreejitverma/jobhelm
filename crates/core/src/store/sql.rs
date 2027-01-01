//! How values are written to SQLite.

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use rusqlite::{
    ToSql,
    types::{Assign, FromSql, FromSqlError, FromSqlResult, Value, ValueRef},
};
use serde::{Serialize, de::DeserializeOwned};

/// The day it was at a moment, where the user is.
pub(super) fn local_day(at: Timestamp) -> Date {
    at.to_zoned_datetime(TimeZone::system()).date()
}

/// A moment, as whole microseconds since 1970, so that it sorts.
pub(super) struct At(pub Timestamp);

impl ToSql for At {
    fn to_sql(&self, target: Assign<'_>) -> rusqlite::Result<()> {
        self.0.as_microsecond().into_sql(target)
    }
}

impl FromSql for At {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Timestamp::from_microsecond(value.as_i64()?)
            .map(Self)
            .map_err(FromSqlError::other)
    }
}

/// A day, as `2026-01-31`.
pub(super) struct Day(pub Date);

impl ToSql for Day {
    fn to_sql(&self, target: Assign<'_>) -> rusqlite::Result<()> {
        self.0.to_string().into_sql(target)
    }
}

impl FromSql for Day {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map(Self)
            .map_err(FromSqlError::other)
    }
}

/// An enum without fields, by the same name it has in JSON.
pub(super) struct Code<T>(pub T);

impl<T: Serialize> Code<T> {
    /// The name, ready to store.
    pub(super) fn to_value(&self) -> rusqlite::Result<Value> {
        match serde_json::to_value(&self.0) {
            Ok(serde_json::Value::String(name)) => Ok(name.into()),
            Ok(_) => Err(rusqlite::Error::ToSqlConversionFailure(
                "only enums without fields can be stored by name".into(),
            )),
            Err(error) => Err(rusqlite::Error::ToSqlConversionFailure(error.into())),
        }
    }
}

impl<T: Serialize> ToSql for Code<T> {
    fn to_sql(&self, target: Assign<'_>) -> rusqlite::Result<()> {
        self.to_value()?.into_sql(target)
    }
}

impl<T: DeserializeOwned> FromSql for Code<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_value(value.as_str()?.into())
            .map(Self)
            .map_err(FromSqlError::other)
    }
}
