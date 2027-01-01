use crate::{
    task::{
        InstanceCount,
        list::TrackedTaskList,
        map::TrackedTaskMap,
    },
};

use tokio::sync::mpsc;

// !- Task Registry

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(crate) enum RegistrationMessage {
    // Register(&'static str),
    Unregister(&'static str),
}

#[derive(Debug, Default)]
pub(crate) struct TaskRegistry {
    tasks: TrackedTaskMap,

    /// inform on changes to active task set
    registration_tx: Option<mpsc::UnboundedSender<RegistrationMessage>>,
}
impl TaskRegistry {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn task_map(&self) -> &TrackedTaskMap {
        &self.tasks
    }
    pub(crate) fn as_task_list(&self) -> TrackedTaskList {
        self.tasks.as_list()
    }

    pub(crate) fn active_task_count(&self) -> usize {
        self.tasks.active_task_count()
    }
    pub(crate) fn has_active_tasks(&self) -> bool {
        self.tasks.has_active_tasks()
    }
    pub(crate) fn total_instance_count(&self) -> InstanceCount {
        self.tasks.instance_count()
    }
    pub(crate) fn task_instance_count(&self, task_name: &'static str) -> InstanceCount {
        self.tasks.task_instance_count(task_name)
    }

    pub(crate) fn init_registration_channel(&mut self) -> mpsc::UnboundedReceiver<RegistrationMessage> {
        tracing::trace!("Initializing registration channel");
        assert!(self.registration_tx.is_none());

        let (tx, rx) = mpsc::unbounded_channel();
        self.registration_tx = Some(tx);
        rx
    }
    pub(crate) fn drop_registration_channel(&mut self) {
        tracing::trace!("Dropping registration channel");
        assert!(self.registration_tx.is_some());

        self.registration_tx = None;
    }
    pub(crate) fn register_task(&mut self, task_name: &'static str) {
        let prev_count = self.task_instance_count(task_name);
        let new_count = prev_count + 1.into();
        tracing::trace!(
            ?task_name,
            %prev_count,
            %new_count,
            "Registering task: {task_name} ({prev_count}->{new_count} instances)",
        );

        self.tasks.0.entry(task_name).or_default().0 += 1;

//         // inform task was registered
//         if let Some(tx) = &self.registration_tx {
//             tracing::trace!("Notifying for registered task");
//
//             if let Err(error) = tx.send(RegistrationMessage::Register(task_name)) {
//                 tracing::warn!(task_name, "Failed to send task registered message to teardown monitor: {error}");
//             }
//         }
    }
    pub(crate) fn unregister_task(&mut self, task_name: &'static str) {
        let prev_count = self.task_instance_count(task_name);
        assert!(prev_count.0 >= 1, "cannot unregister task with count <= 1");
        let new_count = prev_count - 1.into();

        tracing::trace!(
            ?task_name,
            %prev_count,
            %new_count,
            "Unregistering task: {task_name} ({prev_count}->{new_count} instances)",
        );

        *self.tasks.0.entry(task_name).or_default() = new_count;

        // inform task was unregistered
        if let Some(tx) = &self.registration_tx {
            tracing::trace!("Notifying for unregistered task");

            if let Err(error) = tx.send(RegistrationMessage::Unregister(task_name)) {
                tracing::warn!(task_name, "Failed to send task unregistered message to teardown monitor: {error}");
            }
        }
    }
}
