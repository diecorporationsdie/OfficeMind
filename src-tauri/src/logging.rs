// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

//! Logging: local files with rotation (§11 «Логи AI — локально, с ротацией»).

use std::path::Path;

use tracing_subscriber::filter::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Installs a rolling file logger plus a compact stderr logger.
///
/// The returned guard must be kept alive for the process lifetime; dropping it
/// flushes the writer.
pub fn init(log_dir: &Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("officemind_lib=info,officemind=info,warn"));

    let file_layer = std::fs::create_dir_all(log_dir).ok().map(|()| {
        let appender = tracing_appender::rolling::daily(log_dir, "officemind.log");
        let (writer, guard) = tracing_appender::non_blocking(appender);
        (writer, guard)
    });

    match file_layer {
        Some((writer, guard)) => {
            let file = tracing_subscriber::fmt::layer()
                .with_writer(writer)
                .with_ansi(false)
                .with_target(true);
            let stderr = tracing_subscriber::fmt::layer()
                .with_writer(std::io::stderr)
                .with_target(false)
                .compact();
            let _ = tracing_subscriber::registry()
                .with(filter)
                .with(file)
                .with(stderr)
                .try_init();
            Some(guard)
        }
        None => {
            let _ = tracing_subscriber::registry()
                .with(filter)
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_writer(std::io::stderr)
                        .compact(),
                )
                .try_init();
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_is_idempotent_and_never_panics() {
        let dir = tempfile::tempdir().expect("tempdir");
        let guard = init(dir.path());
        // Calling again must not panic even though a subscriber is installed.
        let _ = init(dir.path());
        drop(guard);
    }
}
