// Derived from herdr src/sound.rs (Apache-2.0).
//! Plays a configured notification sound file with an audio player of the
//! client's machine. herdr's compiled-in sounds are not carried over, as
//! their origin is not stated: an alert without a file rings the terminal
//! bell (docs/parity.md).

use std::path::Path;

use crate::alert_host::{AlertHost, succeeds};

/// The reference `Sound`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotificationSound {
    /// The agent finished its work.
    Done,
    /// The agent needs a person.
    Request,
}

struct AudioPlayer {
    program: &'static str,
    args: &'static [&'static str],
}

const MACOS_PLAYERS: &[AudioPlayer] = &[AudioPlayer {
    program: "afplay",
    args: &[],
}];

/// Never bare `aplay`: it does not decode mp3 and plays the bytes as noise.
const LINUX_PLAYERS: &[AudioPlayer] = &[
    AudioPlayer {
        program: "paplay",
        args: &[],
    },
    AudioPlayer {
        program: "pw-play",
        args: &[],
    },
    AudioPlayer {
        program: "ffplay",
        args: &["-nodisp", "-autoexit", "-loglevel", "quiet"],
    },
    AudioPlayer {
        program: "mpg123",
        args: &["-q"],
    },
    AudioPlayer {
        program: "mpv",
        args: &["--no-video", "--really-quiet"],
    },
];

/// Tries the players in order until one exits 0. That one is trusted: a
/// player that chose to stay silent and exits 0 has handled the sound.
/// `false` when none did.
pub(crate) async fn play(host: &AlertHost, path: &Path) -> bool {
    let players = if cfg!(target_os = "macos") {
        MACOS_PLAYERS
    } else {
        LINUX_PLAYERS
    };
    for player in players {
        let mut command = host.command(player.program);
        command.args(player.args).arg(path);
        if succeeds(command).await {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_players_are_the_mp3_capable_ones_in_the_reference_order() {
        let programs: Vec<_> = LINUX_PLAYERS.iter().map(|p| p.program).collect();
        assert_eq!(programs, ["paplay", "pw-play", "ffplay", "mpg123", "mpv"]);
    }
}
