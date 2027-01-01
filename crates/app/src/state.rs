//! What the server and the command line share while they run.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jobhelm_core::{Store, StoreError};

use crate::{
    Kind, Problem, boards::RefreshStatus, secrets::Secrets, secrets::SecretsError,
    services::Services,
};

const WENT_WRONG: &str = "Something went wrong inside JobHelm. Please try again.";

/// A running JobHelm. Cloning it is cheap and shares everything.
#[derive(Clone)]
pub struct App(Arc<Inner>);

struct Inner {
    store: Mutex<Store>,
    services: Arc<dyn Services>,
    secrets: Arc<dyn Secrets>,
    refresh: Mutex<RefreshStatus>,
    /// Held while accounts are read or changed, so that they take turns.
    mail: tokio::sync::Mutex<()>,
    /// Held while the AI settings and their key are read or changed together.
    ai: tokio::sync::Mutex<()>,
}

impl App {
    /// Puts the parts together.
    pub fn new(store: Store, services: Arc<dyn Services>, secrets: Arc<dyn Secrets>) -> Self {
        Self(Arc::new(Inner {
            store: Mutex::new(store),
            services,
            secrets,
            refresh: Mutex::default(),
            mail: tokio::sync::Mutex::default(),
            ai: tokio::sync::Mutex::default(),
        }))
    }

    /// Works with the store on a thread that may block. Nothing else touches
    /// the store until `work` returns.
    pub async fn with_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, Problem> {
        let inner = Arc::clone(&self.0);
        blocking(move || work(&mut lock(&inner.store)))
            .await?
            .map_err(Problem::from)
    }

    /// Works with the password store on a thread that may block: the system can
    /// ask the user for permission.
    pub(crate) async fn with_secrets<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Secrets) -> Result<T, SecretsError> + Send + 'static,
    ) -> Result<T, Problem> {
        let secrets = Arc::clone(&self.0.secrets);
        blocking(move || work(&*secrets))
            .await?
            .map_err(Problem::from)
    }

    /// Works with both on one thread that may block, so that stopping does not
    /// come between their changes. Lock the store only for its own steps: the
    /// system can ask the user for permission in between.
    pub(crate) async fn with_secrets_and_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Secrets, &Mutex<Store>) -> Result<T, Problem> + Send + 'static,
    ) -> Result<T, Problem> {
        let inner = Arc::clone(&self.0);
        blocking(move || work(&*inner.secrets, &inner.store)).await?
    }

    pub(crate) fn services(&self) -> &Arc<dyn Services> {
        &self.0.services
    }

    pub(crate) fn refresh_state(&self) -> MutexGuard<'_, RefreshStatus> {
        lock(&self.0.refresh)
    }

    pub(crate) fn mail_turn(&self) -> &tokio::sync::Mutex<()> {
        &self.0.mail
    }

    pub(crate) fn ai_turn(&self) -> &tokio::sync::Mutex<()> {
        &self.0.ai
    }
}

/// A panic elsewhere does not spoil what these locks guard: the store rolls
/// back an unfinished transaction, and the refresh status is plain data.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a change of several steps to its end. The server drops a request when
/// the browser hangs up, as on a reload, and the change must not stop halfway.
pub(crate) async fn to_the_end<T: Send + 'static>(
    change: impl Future<Output = Result<T, Problem>> + Send + 'static,
) -> Result<T, Problem> {
    tokio::spawn(change)
        .await
        .unwrap_or_else(|_| Err(Problem::new(Kind::Internal, WENT_WRONG)))
}

/// Runs blocking work. A panic in it becomes a problem to report.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Problem> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Problem::new(Kind::Internal, WENT_WRONG))
}
