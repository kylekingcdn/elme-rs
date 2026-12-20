use crate::{
    conf::PoolConfig,
    // repo::Repo,
};
use sqlx::{
    Database, Pool,
    migrate::{Migrate, MigrateError, Migrator},
    pool::PoolOptions,
};
use std::fmt::Debug;
use std::marker::PhantomData;

// !- Management scope

/// Marker trait for managed/unmanaged states
pub trait ManagementScope: Debug + Copy + Clone {}

// ! Unmanaged scope

#[derive(Debug, Copy, Clone)]
pub struct Unmanaged;

impl ManagementScope for Unmanaged {}

// ! Managed scope

#[derive(Debug, Copy, Clone)]
pub struct Managed;

impl ManagementScope for Managed {}

// !- Db struct

#[derive(Debug)]
pub struct Db<S: ManagementScope, D: Database> {
    pool: Pool<D>,
    _scope: PhantomData<S>,
}
impl<S: ManagementScope, D: Database> Clone for Db<S, D> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            _scope: PhantomData,
        }
    }
}

impl<S: ManagementScope, D: Database> Db<S, D> {
    #[must_use]
    fn new_shared(conf: PoolConfig) -> Self {
        let url = conf.url_exposed().expect("Database URL is set");
        let pool_opts: PoolOptions<D> = conf.into();
        let pool = pool_opts
            .connect_lazy(&url)
            .expect("Database URL is valid");

        Self {
            pool,
            _scope: PhantomData
        }
    }

    /// Returns the underlying [`Pool`]
    #[must_use]
    pub fn pool(&self) -> &Pool<D> {
        &self.pool
    }
}

// ! Unmanaged Db

pub type UnmanagedDb<D> = Db<Unmanaged, D>;

impl<D: Database> UnmanagedDb<D> {
    /// Constructs a new [`UnmanagedDb`]
    ///
    /// # Panics
    ///
    /// Panics if the configuration's database url is invalid or missing
    #[must_use]
    pub fn new(conf: PoolConfig) -> Self {
        Self::new_shared(conf)
    }
}

// ! Managed Db

pub type ManagedDb<D> = Db<Managed, D>;

impl<D: Database> ManagedDb<D> {
    /// Constructs a new [`ManagedDb`]
    ///
    /// # Panics
    ///
    /// Panics if the configuration's database url is invalid or missing
    #[must_use]
    pub fn new(conf: PoolConfig) -> Self {
        Self::new_shared(conf)
    }
}
impl<D: Database> ManagedDb<D>
where
    D::Connection: Migrate
{
    /// Builds a new [`ManagedDb`], executing migrations if the config value for `migrate` is true
    ///
    /// ---
    ///
    /// The `migrator` param can be resolved by calling the following from the
    /// integrating bin crate:
    ///
    /// ```rust,ignore
    /// sqlx::migrate!() // path defaults to ./migrations
    /// ```
    ///
    /// or with a custom path:
    ///
    /// ```rust,ignore
    /// sqlx::migrate!("./db/migrations")
    /// ```
    ///
    /// # Errors
    ///
    /// Passes through any encountered [`MigrateError`]'s
    pub async fn new_migrated(
        conf: PoolConfig,
        migrator: Migrator,
    ) -> Result<Self, MigrateError> {
        let migrate = conf.migrate();
        let db = Self::new(conf);

        if migrate {
            db.migrate(migrator).await?;
        } else {
            tracing::info!("Skipping migrations");
        }

        Ok(db)
    }

    /// Executes migrations
    ///
    /// ---
    ///
    /// The `migrator` param can be resolved by calling the following from the
    /// integrating bin crate:
    ///
    /// ```rust,ignore
    /// sqlx::migrate!() // path defaults to ./migrations
    /// ```
    ///
    /// or with a custom path:
    ///
    /// ```rust,ignore
    /// sqlx::migrate!("./db/migrations")
    /// ```
    ///
    /// # Errors
    ///
    /// Passes through any encountered [`MigrateError`]'s
    pub async fn migrate(&self, migrator: Migrator) -> Result<(), MigrateError> {
        //let connect_opts = self.pool.connect_options();
        //let db_host = connect_opts.get_host();
        //let db_database = connect_opts.get_database();

        // FIXME: add db agnostic connection fields struct with option<x> fields. populate all in log calls
        // tracing::info!(?db_host, ?db_database, "Running migrations");
        migrator.run(self.pool()).await?;

        Ok(())
    }
}
