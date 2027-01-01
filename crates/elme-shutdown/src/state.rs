#![doc="Shutdown shared state / inner data"]

use crate::{
    command::{Command, ReloadResult, StopCommand, StopResult},
    config::ShutdownConfig,
    task::{
        handle::TaskHandle,
        registry::{RegistrationMessage, TaskRegistry},
        RegisterError,
    },
    teardown::{
        hook::HookDeps,
        stats::{TeardownStats, TeardownTimeoutStats},
        TeardownMonitor, TeardownMonitorParams,
    },
};

use std::fmt;
use std::process;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

// !- State enums

/// The current stage of the application's lifecycle.
///
/// 1. `Startup`
///    - The '*init*' stage
///    - The application is getting ready to serve its intended purpose
/// 1. `Running`
///    - The '*ready*' stage
///    - After starting up, the application is serving its intended purpose
/// 1. `Teardown`
///    - The '*cleanup*' stage
///    - All work stopped, all non-globals dropped, control returns to `main`
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LifecycleStage {
    /// The application is getting ready to serve its intended purpose
    Startup,
    /// The application is serving its intended purpose
    Running,
    /// The application is stopping work. Non-globals become dropped and control returns to `main`
    Teardown,
}
impl LifecycleStage {
    /// Returns true if matches `Startup` variant
    #[must_use]
    pub fn is_startup(&self) -> bool {
        *self == Self::Startup
    }
    /// Returns true if matches `Running` variant
    #[must_use]
    pub fn is_running(&self) -> bool {
        *self == Self::Running
    }
    /// Returns true if matches `Teardown` variant
    #[must_use]
    pub fn is_teardown(&self) -> bool {
        *self == Self::Teardown
    }
}
impl fmt::Display for LifecycleStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Startup => "Startup",
            Self::Running => "Running",
            Self::Teardown => "Teardown",
        };
        write!(f, "{name}")
    }
}

/// Describes the current action being taken by the application.
///
/// # Usage
///
/// While not used internally, it is provided as an additional method of inferring
/// application state, and may prove useful for logging, reporting, etc.
///
/// # Comparison to `LifecycleStage`
///
// ! FIXME: make color output conditional based on running on docsrs
#[doc = include_str!("../doc/run_state.md")]
#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RunState {
    /// The application is in it's first `Startup` stage
    FirstStart,
    /// The application is currently running, no commands are issued or pending
    Ready,
    /// The application is currently reloading
    Reloading,
    /// The application is currently stopping
    Stopping,
}
impl RunState {
    /// Returns true if matches `FirstStart` variant
    #[must_use]
    pub fn is_first_start(&self) -> bool {
        *self == Self::FirstStart
    }
    /// Returns true if matches `Ready` variant
    #[must_use]
    pub fn is_ready(&self) -> bool {
        *self == Self::Ready
    }
    /// Returns true if matches `Reloading` variant
    #[must_use]
    pub fn is_reloading(&self) -> bool {
        *self == Self::Reloading
    }
    /// Returns true if matches `Stopping` variant
    #[must_use]
    pub fn is_stopping(&self) -> bool {
        *self == Self::Stopping
    }
}
impl fmt::Display for RunState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::FirstStart => "First start",
            Self::Ready => "Ready",
            Self::Reloading => "Reloading",
            Self::Stopping => "Stopping",
        };
        write!(f, "{name}")
    }
}

// !- Operation errors

/// Possible error types for calls to [`inform_starting()`](crate::ShutdownManager::inform_starting)
#[derive(Debug, thiserror::Error)]
pub enum InformStartingError {
    /// `inform_starting()` was called multiple times in a row
    #[error("Inform starting was already called")]
    AlreadyStarting,
    /// Failed because the current state does not support entering `Startup`
    ///
    /// Valid states are:
    /// - At very first startup sequence
    /// - After teardown completes (if command == `Reload`)
    #[error("Cannot be called before teardown completes")]
    InvalidState,
    /// Failed because the current command is not `Reload`
    #[error("Cannot be called after first startup without an issued reload command. Currently issued command: {0}")]
    SubsequentStartNonReload(Command),
}

/// Possible error types for calls to [`inform_started()`](crate::ShutdownManager::inform_started)
#[derive(Debug, thiserror::Error)]
pub enum InformStartedError {
    /// Failed because `inform_started()` was called without first calling `inform_starting()`
    #[error("inform_starting() must be called before inform_started()")]
    NotStarting,
}

/// Type alias for an  async mutable [`SharedState`].
///
/// Simply [`SharedState`] wrapped in a [`Mutex`] and then an [`Arc`].
///
/// Provided for the sole purpose of reducing type definition annoyances + imports..
pub(crate) type LockingSharedState = Arc<Mutex<SharedState>>;

/// Core shutdown state
///
/// Provides async access to core functions, state data, and messaging contexts.
///
/// While most shutdown logic is handled here, construction of types that use
/// [`SharedState`] must be handled in the parent context.
#[derive(Debug)]
pub(crate) struct SharedState {
    /// user provided options
    options: ShutdownConfig,

    startup_done_token: Option<CancellationToken>,
    teardown_start_token: CancellationToken,
    teardown_done_token: CancellationToken,

    /// retains current set of registered tasks to handle gracefully
    task_registry: TaskRegistry,

    /// currently issued command, clears upon ready state
    issued_command: Option<Command>,

    /// currently pending command
    ///
    /// commands issued during startup are temporarily stored
    /// as a pending command.
    ///
    /// This is done to help avoid inconsistent state, as it ensures that
    /// the lifecycle stage, and any dependent signals (`app_should_start`, `is_tearing_down`, etc)
    /// remain constant throughout startup.
    ///
    /// Once startup is finished (by calling `inform_started`), `pending_command` will become the
    /// `issued_command` and be handled
    pending_command: Option<Command>,

    hook_deps: HookDeps,
}
impl SharedState {
    pub(crate) fn new(
        options: ShutdownConfig,
        #[cfg(feature = "progress")]
        progress: indicatif::MultiProgress,
    ) -> Self {
        Self {
            options,
            startup_done_token: None,
            teardown_start_token: CancellationToken::new(),
            teardown_done_token: CancellationToken::new(),
            task_registry: TaskRegistry::new(),
            issued_command: None,
            pending_command: None,
            hook_deps: HookDeps::new(
                options,
                #[cfg(feature = "progress")]
                progress,
            ),
        }
    }

    #[allow(dead_code)] // feature-dependant
    #[must_use]
    pub(crate) fn hook_deps(&self) -> &HookDeps {
        &self.hook_deps
    }

    pub(crate) fn options(&self) -> ShutdownConfig {
        self.options
    }
    // gets wiped on teardown done
    // gets rebuilt on [`inform_starting`]
    pub(crate) fn _startup_done_token(&self) -> Option<CancellationToken> {
        self.startup_done_token.clone()
    }
    pub(crate) fn teardown_start_token(&self) -> CancellationToken {
        self.teardown_start_token.clone()
    }
    pub(crate) fn teardown_done_token(&self) -> CancellationToken {
        self.teardown_done_token.clone()
    }
    pub(crate) fn task_registry(&self) -> &TaskRegistry {
        &self.task_registry
    }
    pub(crate) fn register_task(shared: &LockingSharedState, task_name: &'static str) -> Result<TaskHandle, RegisterError> {
        let mut locked = shared.lock().unwrap();
        if locked.teardown_started() {
            Err(RegisterError::TearingDown(task_name))
        } else {
            locked.task_registry.register_task(task_name);
            let handle = TaskHandle::new(task_name, shared.clone());
            Ok(handle)
        }
    }
    #[cfg(feature = "instance-ids")]
    pub(crate) fn register_task_with_id(
        shared: &LockingSharedState,
        task_name: &'static str,
        instance_id: impl fmt::Display,
    ) -> Result<TaskHandle, RegisterError> {
        let mut locked = shared.lock().unwrap();
        if locked.teardown_started() {
            Err(RegisterError::TearingDown(task_name))
        } else {
            locked.task_registry.register_task(task_name);
            let handle = TaskHandle::new_with_id(task_name, instance_id, shared.clone());
            Ok(handle)
        }
    }
    pub(crate) fn unregister_task(shared: &LockingSharedState, task_name: &'static str) {
        shared.lock().unwrap().task_registry.unregister_task(task_name);
    }

    pub(crate) fn issued_command(&self) -> Option<Command> {
        self.issued_command
    }
    pub(crate) fn pending_command(&self) -> Option<Command> {
        self.pending_command
    }

    /// Returns true after calling [`inform_starting`](Self::inform_starting), up until [`inform_started`](Self::inform_started) is called
    pub(crate) fn startup_in_progress(&self) -> bool {
        self.startup_done_token.as_ref().is_some_and(|t| !t.is_cancelled())
    }
    /// Returns true once [`inform_started`](Self::inform_started) is called
    pub(crate) fn startup_done(&self) -> bool {
        self.startup_done_token.as_ref().is_some_and(CancellationToken::is_cancelled)
    }
    /// Returns true after teardown has began
    ///
    /// Continues to return true once teardown finishes
    ///
    /// For reload commands, it will begin returning false again
    /// once [`inform_starting`](Self::inform_starting) is called
    pub(crate) fn teardown_started(&self) -> bool {
        self.teardown_start_token.is_cancelled()
    }
    /// After a stop/reload command is issued, returns true once all tasks are finished
    pub(crate) fn _teardown_done(&self) -> bool {
        self.teardown_done_token.is_cancelled()
    }

    // current stage of app lifecycle
    pub(crate) fn lifecycle_stage(&self) -> LifecycleStage {
        if self.startup_done() {
            if self.teardown_started() {
                LifecycleStage::Teardown
            } else {
                LifecycleStage::Running
            }
        } else {
            LifecycleStage::Startup
        }
    }
    // current state of app
    pub(crate) fn run_state(&self) -> RunState {
        match &self.issued_command {
            None => {
                if self.startup_done() {
                    RunState::Ready
                } else {
                    RunState::FirstStart
                }
            },
            Some(issued) => {
                match issued {
                    Command::Reload => RunState::Reloading,
                    Command::Stop {..} => RunState::Stopping,
                }
            }
        }
    }

    pub(crate) fn app_should_start(&self) -> bool {
        match self.issued_command {
            None |
            Some(Command::Reload) => true,
            Some(Command::Stop(..)) => false,
        }
    }

    pub(crate) fn inform_starting(shared: &LockingSharedState) -> Result<(),InformStartingError> {
        tracing::debug!("inform_starting() called");

        let mut locked = shared.lock().unwrap();

        if let Some(token) = &locked.startup_done_token {
            if token.is_cancelled() {
                Err(InformStartingError::InvalidState)
            } else {
                Err(InformStartingError::AlreadyStarting)
            }
        }
        // first start can be inferred by teardown done token.
        // it will be not cancelled on first start. the initial token cancelled check
        // covers cases of pre-mature calls. Therefore teardown_done can be used without concern for
        // valid lifecycle state when called.
        else {
            // indicates first start (issued command must be None)
            #[allow(clippy::if_not_else)]
            if !locked.teardown_done_token.is_cancelled() {
                // internal error, it shouldn't be possible to have a command issued on first startup (only pending)
                assert!(locked.issued_command.is_none(), "Unexpected state encountered. This is a bug. Please report it.");
            }
            // must be subsequent start, issued command must be reload
            else {
                // internal error, it shouldn't be possible to have a cancelled teardown done
                // token without having a command issued
                assert!(locked.issued_command.is_some(), "Unexpected state encountered. This is a bug. Please report it.");
                // user error - attempting startup after stop
                if let Some(cmd) = locked.issued_command && !cmd.is_reload() {
                    return Err(InformStartingError::SubsequentStartNonReload(cmd))
                }
            }
            // valid
            tracing::info!("App entering starting status");

            // rebuild startup token
            locked.startup_done_token = Some(CancellationToken::new());

            // TODO: drop lock here?

            // rebuild teardown done token
            locked.teardown_done_token = CancellationToken::new();

            Ok(())
        }
    }
    pub(crate) fn inform_started(shared: &LockingSharedState) -> Result<(), InformStartedError> {
        tracing::debug!("inform_started() called");

        let mut locked = shared.lock().unwrap();

        if locked.startup_in_progress() {
            tracing::info!("App entering started status");

            // clear issued command, lifecycle/run states transitions to running/ready
            locked.issued_command = None;

            // notify started
            locked.startup_done_token.as_ref().expect("should have a startup token").cancel();

            // must be called *after* the startup done token is cancelled
            let pending_cmd = locked.promote_pending_command();

            drop(locked);

            if let Some(cmd) = pending_cmd {
                tracing::info!(%cmd, "Processing pending command: {cmd}");
                match cmd {
                    Command::Stop(..) |
                    Command::Reload => {
                        Self::start_teardown(shared);
                    }
                }
            }
            Ok(())
        } else {
            Err(InformStartedError::NotStarting)
        }
    }

    pub(crate) fn start_teardown(shared: &LockingSharedState) {
        tracing::info!("Pre-teardown is starting now");

        let mut locked = shared.lock().unwrap();
        assert!(locked.startup_done_token.as_ref().is_some_and(CancellationToken::is_cancelled));
        assert!(!locked.teardown_start_token.is_cancelled());
        assert!(!locked.teardown_done_token.is_cancelled());

        // assign a channel for registration messages
        let register_rx = locked.task_registry.init_registration_channel();

        // init teardown monitor
        let callback_shared = shared.clone();
        let finish_callback = || {
            let shared = callback_shared;
            Self::finish_teardown(&shared);
        };
        locked.spawn_teardown_monitor(register_rx, finish_callback);

        locked.teardown_start_token.cancel();
    }

    pub(crate) fn finish_teardown(shared: &LockingSharedState) {
        tracing::info!("Post-teardown complete, wrapping up");

        let mut locked = shared.lock().unwrap();
        assert!(locked.startup_done_token.as_ref().is_some_and(CancellationToken::is_cancelled));
        assert!(locked.teardown_start_token.is_cancelled());
        assert!(!locked.teardown_done_token.is_cancelled());
        assert!(!locked.task_registry.has_active_tasks());

        // clear the startup done token, rebuild it upon inform starting
        locked.startup_done_token = None;
        // rebuild teardown started token
        locked.teardown_start_token = CancellationToken::new();

        // close the task registration channel
        locked.task_registry.drop_registration_channel();

        // notify teardown done
        locked.teardown_done_token.cancel();
    }

    fn spawn_teardown_monitor<F>(
        &self,
        registration_rx: mpsc::UnboundedReceiver<RegistrationMessage>,
        finish_callback: F,
    )
    where
        F: FnOnce() + Send + 'static,
    {
        tracing::trace!("Spawning teardown monitor");

        let params = TeardownMonitorParams {
            options: self.options,
            initial_tasks: self.task_registry.task_map().clone(),
            registration_rx,
            hook_deps: self.hook_deps.clone(),
        };
        // init teardown monitor
        let monitor = TeardownMonitor::new(params);
        // run teardown monitor in background
        tokio::spawn(async move {
            // handle termination on timeout
            if let Err(_stats) = monitor.start().await {
                tracing::debug!("Teardown timed out while waiting for tasks to gracefully stop.");
                tracing::warn!("Terminating now.");
                process::exit(1);
            }

            // call finish closure/fn
            finish_callback();
        });
    }

    pub(crate) fn on_teardown(&mut self, f: impl Fn(&TeardownStats) + Send + Sync + 'static) {
        self.hook_deps.callbacks.on_teardown = Some(Arc::new(f));
    }
    pub(crate) fn unset_on_teardown(&mut self) {
        self.hook_deps.callbacks.on_teardown = None;
    }
    pub(crate) fn on_timeout(&mut self, f: impl Fn(&TeardownTimeoutStats) + Send + Sync + 'static) {
        self.hook_deps.callbacks.on_timeout = Some(Arc::new(f));
    }
    pub(crate) fn unset_on_timeout(&mut self) {
        self.hook_deps.callbacks.on_timeout = None;
    }

    pub(crate) fn reload(&mut self) -> ReloadResult {
        tracing::trace!("Attempting to issue reload command");
        let input_cmd = Command::Reload;

        let result = {
            // reload explicitly disabled
            if !self.options.reload_support {
                ReloadResult::Disabled
            }
            // stop issued in either command
            else if let Some(Command::Stop(cmd)) = self.issued_command {
                ReloadResult::Stopping(cmd)
            }
            else if let Some(Command::Stop(cmd)) = self.pending_command {
                ReloadResult::Stopping(cmd)
            }
            // reload has been issued as pending
            else if let Some(Command::Reload) = self.pending_command {
                ReloadResult::AlreadyIssued
            }
            // reload issued, may already have entered startup stage
            else if let Some(Command::Reload) = self.issued_command {
                if self.startup_in_progress() {
                    // current reload has already entered startup, accept as pending
                    ReloadResult::Pending
                } else {
                    // issued and has not begun startup yet, ignore
                    ReloadResult::AlreadyIssued
                }
            }

            // no commands currently stored
            else if self.startup_done() { // supports first start prior to inform_starting()
                // not in startup, issue immediately
                ReloadResult::Issued
            } else {
                // starting up, store in pending until startup is done
                ReloadResult::Pending
            }
        };

        match result {
            ReloadResult::Issued => {
                self.issued_command = Some(input_cmd);
                tracing::info!(cmd=%input_cmd, "Storing reload command as issued");
            },
            ReloadResult::Pending => {
                self.pending_command = Some(input_cmd);
                tracing::info!(cmd=%input_cmd, "Storing reload command as pending");
            },
            ReloadResult::AlreadyIssued => {
                tracing::warn!(cmd=%input_cmd, "Ignoring reload command, already issued");
            },
            ReloadResult::Disabled => {
                tracing::warn!(cmd=%input_cmd, "Ignoring reload command, support disabled in config");
            },
            ReloadResult::Stopping(cmd) => {
                tracing::warn!(%cmd, "Ignoring reload command, stop has been requested");
            },
        }
        result
    }
    pub(crate) fn stop(&mut self, exit_code: u8) -> StopResult {
        tracing::trace!(exit_code, "Attempting to issue stop command");
        let input_cmd = StopCommand { exit_code };

        let result = {
            // currently have a pending command
            if let Some(cmd) = self.pending_command {
                match cmd {
                    // pending stop, return already issued
                    Command::Stop(stop_cmd) => StopResult::AlreadyIssued(stop_cmd),
                    // pending reload, promote reload to stop
                    Command::Reload => {
                        tracing::trace!("Stop is replacing pending reload");
                        StopResult::PendingUpgrade(input_cmd)
                    }
                }
            }

            // currently have an issued command
            else if let Some(cmd) = self.issued_command {
                // if starting up, store in pending (which is empty, per above)
                if self.startup_in_progress() { // can infer startup # > 1, command is in `issued`
                    StopResult::Pending(input_cmd)
                }
                // not yet starting up, either replace issued reload or ignore as already issued
                else {
                    match cmd {
                        // issued stop, return already issued
                        Command::Stop(stop_cmd) => StopResult::AlreadyIssued(stop_cmd),
                        // issued reload, promote reload to stop
                        Command::Reload => {
                            tracing::trace!("Stop is replacing reload, startup hasn't begun");
                            StopResult::IssuedUpgrade(input_cmd)
                        }
                    }
                }
            }

            // no commands issued
            else if self.startup_done() { // supports first start prior to inform_starting()
                // not in startup, issue immediately
                StopResult::Issued(input_cmd)
            } else {
                // starting up, store in pending until startup is done
                StopResult::Pending(input_cmd)
            }
        };
        match result {
            StopResult::Issued(cmd) => {
                self.issued_command = Some(cmd.into());
                tracing::info!(%cmd, "Storing stop command as issued");
            },
            StopResult::IssuedUpgrade(cmd) => {
                self.issued_command = Some(cmd.into());
                tracing::info!(%cmd, "Upgraded issued_command to Stop");
            },
            StopResult::Pending(cmd) => {
                self.pending_command = Some(cmd.into());
                tracing::info!(%cmd, "Storing stop command as pending");
            },
            StopResult::PendingUpgrade(cmd) => {
                self.pending_command = Some(cmd.into());
                tracing::info!(%cmd, "Upgraded pending_command to Stop");
            },
            StopResult::AlreadyIssued(cmd) => {
                tracing::warn!(%cmd, "Ignoring stop command, already issued");
            },
        }
        result
    }

    /// promotes the pending command (if one exists), to issued
    fn promote_pending_command(&mut self) -> Option<Command> {
        if self.pending_command.is_some() {
            assert!(self.startup_done(), "Pending commands can't be processed during startup");
            assert!(self.issued_command.is_none(), "Pending commands shouldn't coexist with issued commands outside of startup");

            self.issued_command = self.pending_command;
            self.pending_command = None;

            self.issued_command
        } else {
            None
        }
    }
}
