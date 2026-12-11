// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Server-sent events for the UI (§7.1 «Notify UI», §6.3 «счётчики обновляются (WS)»).

use serde::Serialize;
use tokio::sync::broadcast;

/// Every event the frontend can receive over the WebSocket.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiEvent {
    /// A new (non-historical) message became a CRM record — drives the toast.
    NewApplication {
        client_id: String,
        client_name: String,
        channel: String,
        application_id: String,
        preview: String,
    },
    /// An application was ingested as historical — updates counters only.
    HistoricalIngested { channel: String, count: i64 },
    /// Two applications were merged into one client.
    Merged {
        client_id: String,
        client_name: String,
        channels: Vec<String>,
        count: i64,
    },
    /// Outbound result (§6.3).
    OutboundSent {
        message_id: String,
        application_id: Option<String>,
        channel: String,
        recipient: String,
        external_id: String,
    },
    OutboundFailed {
        message_id: String,
        application_id: Option<String>,
        channel: String,
        error: String,
    },
    /// A sync pass finished — the channel accordion refreshes its counters.
    SyncFinished {
        channel_id: String,
        new_count: i64,
        archive_count: i64,
        duplicates: i64,
    },
    /// Channel liveness changed.
    ChannelStatus {
        channel_id: String,
        online: bool,
        error: Option<String>,
    },
    /// Settings or mode changed (AI / Manual badge).
    ModeChanged { ai_enabled: bool },
}

/// Fan-out hub. Cheap to clone; slow subscribers are dropped rather than blocking.
#[derive(Clone)]
pub struct EventHub {
    tx: broadcast::Sender<UiEvent>,
}

impl EventHub {
    pub fn new(capacity: usize) -> Self {
        let (tx, _rx) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<UiEvent> {
        self.tx.subscribe()
    }

    /// Publish without ever failing the caller: if nobody listens, nothing happens.
    pub fn publish(&self, event: UiEvent) {
        let _ = self.tx.send(event);
    }

    pub fn receiver_count(&self) -> usize {
        self.tx.receiver_count()
    }
}

impl Default for EventHub {
    fn default() -> Self {
        Self::new(512)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn events_reach_subscribers() {
        let hub = EventHub::default();
        let mut rx = hub.subscribe();
        hub.publish(UiEvent::ModeChanged { ai_enabled: true });
        let ev = rx.recv().await.expect("event");
        match ev {
            UiEvent::ModeChanged { ai_enabled } => assert!(ai_enabled),
            _ => panic!("wrong event"),
        }
    }

    #[tokio::test]
    async fn publishing_without_subscribers_is_fine() {
        let hub = EventHub::default();
        hub.publish(UiEvent::HistoricalIngested {
            channel: "telegram".into(),
            count: 3,
        });
        assert_eq!(hub.receiver_count(), 0);
    }

    #[test]
    fn event_serializes_with_a_type_tag() {
        let json = serde_json::to_value(UiEvent::OutboundSent {
            message_id: "m".into(),
            application_id: None,
            channel: "telegram".into(),
            recipient: "@anna".into(),
            external_id: "42".into(),
        })
        .unwrap();
        assert_eq!(json["type"], "outbound_sent");
        assert_eq!(json["channel"], "telegram");
    }
}
