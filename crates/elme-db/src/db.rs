use crate::conf::PoolConfig;

#[cfg(feature = "blueprint")]
use crate::blueprint::BlueprintTarget;

use sqlx::{
    Connection, Database,
    migrate::{Migrate, MigrateError, Migrator},
    pool::{Pool, PoolOptions},
};
use std::fmt::Debug;
use std::marker::PhantomData;
use std::str::FromStr;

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

// !- Seal scope

/// Marker trait for managed/unmanaged states
pub trait DbSeal: Debug + Copy + Clone {}

// ! Sealed scope

#[derive(Debug, Copy, Clone)]
pub struct Sealed;
impl DbSeal for Sealed {}

// ! Unsealed scope

#[derive(Debug, Copy, Clone)]
pub struct Unsealed;
impl DbSeal for Unsealed {}

// !- Db struct

#[derive(Debug)]
pub struct Db<M: ManagementScope, D: Database, S: DbSeal = Unsealed> {
    pool: Pool<D>,
    sealed_pool: SealedPool<D>,
    _scope: PhantomData<M>,
    _sealed: PhantomData<S>,
}
impl<M: ManagementScope, D: Database, S: DbSeal> Clone for Db<M, D, S> {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            sealed_pool: self.sealed_pool.clone(),
            _scope: PhantomData,
            _sealed: PhantomData,
        }
    }
}

impl<M: ManagementScope, D: Database, S: DbSeal> Db<M, D, S> {
    #[must_use]
    fn new_shared(conf: PoolConfig) -> Self {
        let url = conf.url_exposed()
            .expect("Database URL is set");
        let connect_opts = <D::Connection as Connection>::Options::from_str(&url)
            .expect("Database URL is valid");

        let pool_opts = conf.into();
        Self::new_shared_with(pool_opts, connect_opts)
    }

    fn new_shared_with(pool_opts: PoolOptions<D>, connect_opts: <D::Connection as Connection>::Options) -> Self {
        let pool = pool_opts.connect_lazy_with(connect_opts);
        Self {
            sealed_pool: pool.clone().into(),
            pool,
            _scope: PhantomData,
            _sealed: PhantomData,
        }
    }

    #[cfg(feature = "blueprint")]
    #[must_use]
    pub fn repo<R>(&self) -> R
    where
        R: BlueprintTarget<D> + From<Pool<D>>,
    {
        R::from(self.pool.clone())
    }
}
impl<M: ManagementScope, D: Database> Db<M, D, Unsealed> {
    /// Returns the underlying [`Pool`], unsealed (unfettered access)
    #[must_use]
    pub fn pool(&self) -> &Pool<D> {
        &self.pool
    }
}
impl<M: ManagementScope, D: Database> Db<M, D, Sealed> {
    /// Returns the underlying [`Pool`], sealed (access exclusively restricted to permitted blueprints)
    #[must_use]
    pub fn pool(&self) -> &SealedPool<D> {
        &self.sealed_pool
    }
}

// ! Unmanaged Db

pub type UnmanagedDb<D, S = Unsealed> = Db<Unmanaged, D, S>;
pub type UnmanagedDbSealed<D> = Db<Unmanaged, D, Sealed>;

impl<D: Database, S: DbSeal> UnmanagedDb<D, S> {
    /// Constructs a new [`UnmanagedDb`]
    ///
    /// # Panics
    ///
    /// Panics if the configuration's database url is invalid or missing
    #[must_use]
    pub fn new(conf: PoolConfig) -> Self {
        // FIXME: allow providing connect options
        Self::new_shared(conf)
    }
}

// ! Managed Db

pub type ManagedDb<D, S = Unsealed> = Db<Managed, D, S>;
pub type ManagedDbSealed<D> = Db<Managed, D, Sealed>;

impl<D: Database, S: DbSeal> ManagedDb<D, S> {
    /// Constructs a new [`ManagedDb`]
    ///
    /// # Panics
    ///
    /// Panics if the configuration's database url is invalid or missing
    #[must_use]
    pub fn new(conf: PoolConfig) -> Self {
        // FIXME: allow providing connect options
        Self::new_shared(conf)
    }
}
impl<D: Database, S: DbSeal> ManagedDb<D, S>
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
        migrator.run(&self.pool).await?;

        Ok(())
    }
}

// !- Sealed pool

#[derive(Debug)]
pub struct SealedPool<D: Database>(Pool<D>);

impl<D: Database> Clone for SealedPool<D> {
    fn clone(&self) -> Self {
        SealedPool(self.0.clone())
    }
}
impl<D: Database> SealedPool<D> {
    #[must_use]
    pub fn new(pool: Pool<D>) -> Self {
        Self(pool)
    }
    pub(crate) fn inner(&self) -> &Pool<D> {
        &self.0
    }
}
impl<D: Database> From<Pool<D>> for SealedPool<D> {
    fn from(pool: Pool<D>) -> Self {
        Self::new(pool)
    }
}
