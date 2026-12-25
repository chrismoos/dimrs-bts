use super::*;

pub(crate) struct TestGateway {
    pub gateway: Gateway,
    pub calls: Sender<Event>,
    pub groups: Sender<Event>,
    commands: Receiver<Command>,
}

impl TestGateway {
    pub fn new() -> Self {
        let (commands, receiver) = crossbeam_channel::bounded(COMMAND_CAPACITY);
        let (call_tx, calls) = crossbeam_channel::bounded(EVENT_CAPACITY);
        let (group_tx, groups) = crossbeam_channel::bounded(EVENT_CAPACITY);
        let (stop, _) = crossbeam_channel::bounded(1);
        Self {
            gateway: Gateway(Arc::new(Shared {
                commands,
                calls,
                groups,
                stop,
                worker: std::sync::Mutex::new(None),
            })),
            commands: receiver,
            calls: call_tx,
            groups: group_tx,
        }
    }

    pub fn next_command(&self) -> String {
        match self.commands.try_recv().expect("expected gateway command") {
            Command::Dial {
                id, called, caller, ..
            } => format!("dial:{id}:{called}:{caller}"),
            Command::Ringing(id) => format!("ring:{id}"),
            Command::Answer(id) => format!("answer:{id}"),
            Command::Release { id, status } => format!("release:{id}:{status}"),
            Command::Digit { id, digit } => format!("digit:{id}:{}", digit.map_or('-', char::from)),
        }
    }
}
