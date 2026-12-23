// Derived from herdr src/config/sound.rs (Apache-2.0).
//! `[ui.sound]`: whether synthesized notification sounds fire, which file
//! each one plays and the per-agent overrides.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::agent::Agent;
use crate::sound::NotificationSound;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SoundConfig {
    pub enabled: bool,
    /// Optional mp3 file path used for all notification sounds.
    /// Relative paths are resolved from the config file's directory.
    pub path: Option<PathBuf>,
    /// Optional mp3 file path for "done" notifications.
    /// Relative paths are resolved from the config file's directory.
    pub done_path: Option<PathBuf>,
    /// Optional mp3 file path for "request" notifications.
    /// Relative paths are resolved from the config file's directory.
    pub request_path: Option<PathBuf>,
    pub agents: AgentSoundOverrides,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct AgentSoundOverrides {
    pub pi: AgentSoundSetting,
    pub claude: AgentSoundSetting,
    pub codex: AgentSoundSetting,
    pub gemini: AgentSoundSetting,
    pub cursor: AgentSoundSetting,
    pub devin: AgentSoundSetting,
    pub agy: AgentSoundSetting,
    pub cline: AgentSoundSetting,
    pub open_code: AgentSoundSetting,
    pub github_copilot: AgentSoundSetting,
    pub kimi: AgentSoundSetting,
    pub kiro: AgentSoundSetting,
    pub droid: AgentSoundSetting,
    pub amp: AgentSoundSetting,
    pub grok: AgentSoundSetting,
    pub hermes: AgentSoundSetting,
    pub kilo: AgentSoundSetting,
    pub qodercli: AgentSoundSetting,
    pub qwen: AgentSoundSetting,
    pub letta: AgentSoundSetting,
    pub maki: AgentSoundSetting,
    pub muse: AgentSoundSetting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSoundSetting {
    #[default]
    Default,
    On,
    Off,
}

impl SoundConfig {
    /// The reference `allows`: sound fires unless disabled globally or for
    /// this agent. `None` (unidentified agent) takes the default setting.
    pub fn allows(&self, agent: Option<Agent>) -> bool {
        if !self.enabled {
            return false;
        }
        !matches!(self.agents.for_agent(agent), AgentSoundSetting::Off)
    }

    /// The file for `sound`: its own path, else the shared one. Relative
    /// paths start at `config_dir`, the config file's directory.
    pub(crate) fn path_for(&self, sound: NotificationSound, config_dir: &Path) -> Option<PathBuf> {
        let path = match sound {
            NotificationSound::Done => self.done_path.as_ref(),
            NotificationSound::Request => self.request_path.as_ref(),
        };
        path.or(self.path.as_ref())
            .map(|path| config_dir.join(path))
    }

    /// The configured files that will not play, or may not: like the
    /// reference, a file that is not an mp3 is still handed to the players.
    pub(crate) fn diagnostics(&self, config_dir: &Path) -> Vec<String> {
        let mut diagnostics = Vec::new();
        for (field, path) in [
            ("ui.sound.path", &self.path),
            ("ui.sound.done_path", &self.done_path),
            ("ui.sound.request_path", &self.request_path),
        ] {
            let Some(path) = path else {
                continue;
            };
            let file = config_dir.join(path);
            let at = format!(
                "{field} = {} resolves to {}",
                path.display(),
                file.display()
            );
            let mp3 = file
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mp3"));
            if !mp3 {
                diagnostics.push(format!(
                    "unsupported sound file format: {at}; expected an mp3 file; the terminal bell rings if no player accepts it"
                ));
            } else if !file.exists() {
                diagnostics.push(format!("missing sound file: {at}; using the terminal bell"));
            } else if !file.is_file() {
                diagnostics.push(format!("invalid sound file: {at}; using the terminal bell"));
            }
        }
        diagnostics
    }
}

impl AgentSoundOverrides {
    pub fn for_agent(&self, agent: Option<Agent>) -> AgentSoundSetting {
        match agent {
            Some(Agent::Pi) => self.pi,
            Some(Agent::Claude) => self.claude,
            Some(Agent::Codex) => self.codex,
            Some(Agent::Gemini) => self.gemini,
            Some(Agent::Cursor) => self.cursor,
            Some(Agent::Devin) => self.devin,
            Some(Agent::Antigravity) => self.agy,
            Some(Agent::Cline) => self.cline,
            Some(Agent::Omp) | Some(Agent::Mastracode) => AgentSoundSetting::Default,
            Some(Agent::OpenCode) => self.open_code,
            Some(Agent::GithubCopilot) => self.github_copilot,
            Some(Agent::Kimi) => self.kimi,
            Some(Agent::Kiro) => self.kiro,
            Some(Agent::Droid) => self.droid,
            Some(Agent::Amp) => self.amp,
            Some(Agent::Grok) => self.grok,
            Some(Agent::Hermes) => self.hermes,
            Some(Agent::Kilo) => self.kilo,
            Some(Agent::Qodercli) => self.qodercli,
            Some(Agent::Qwen) => self.qwen,
            Some(Agent::Letta) => self.letta,
            Some(Agent::Maki) => self.maki,
            Some(Agent::Muse) => self.muse,
            None => AgentSoundSetting::Default,
        }
    }
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            path: None,
            done_path: None,
            request_path: None,
            agents: AgentSoundOverrides::default(),
        }
    }
}

impl Default for AgentSoundOverrides {
    fn default() -> Self {
        Self {
            pi: AgentSoundSetting::Default,
            claude: AgentSoundSetting::Default,
            codex: AgentSoundSetting::Default,
            gemini: AgentSoundSetting::Default,
            cursor: AgentSoundSetting::Default,
            devin: AgentSoundSetting::Default,
            agy: AgentSoundSetting::Default,
            cline: AgentSoundSetting::Default,
            open_code: AgentSoundSetting::Default,
            github_copilot: AgentSoundSetting::Default,
            kimi: AgentSoundSetting::Default,
            kiro: AgentSoundSetting::Default,
            droid: AgentSoundSetting::Off,
            amp: AgentSoundSetting::Default,
            grok: AgentSoundSetting::Default,
            hermes: AgentSoundSetting::Default,
            kilo: AgentSoundSetting::Default,
            qodercli: AgentSoundSetting::Default,
            qwen: AgentSoundSetting::Default,
            letta: AgentSoundSetting::Default,
            maki: AgentSoundSetting::Default,
            muse: AgentSoundSetting::Default,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn sound_table_config_parses() {
        let config: crate::config::Config = toml::from_str(
            r#"
[ui.sound]
enabled = true
path = "sounds/all.mp3"
done_path = "sounds/done.mp3"
request_path = "/tmp/request.mp3"

[ui.sound.agents]
droid = "off"
claude = "on"
"#,
        )
        .unwrap();
        assert!(config.ui.sound.enabled);
        assert_eq!(config.ui.sound.path, Some(PathBuf::from("sounds/all.mp3")));
        assert_eq!(
            config.ui.sound.done_path,
            Some(PathBuf::from("sounds/done.mp3"))
        );
        assert_eq!(
            config.ui.sound.request_path,
            Some(PathBuf::from("/tmp/request.mp3"))
        );
        assert_eq!(config.ui.sound.agents.droid, AgentSoundSetting::Off);
        assert_eq!(config.ui.sound.agents.claude, AgentSoundSetting::On);
        assert_eq!(config.ui.sound.agents.pi, AgentSoundSetting::Default);
    }

    #[test]
    fn allows_honors_enabled_and_agent_overrides() {
        let sound = SoundConfig::default();
        assert!(sound.allows(None));
        assert!(sound.allows(Some(Agent::Claude)));
        assert!(!sound.allows(Some(Agent::Droid)));
        let silent = SoundConfig {
            enabled: false,
            ..SoundConfig::default()
        };
        assert!(!silent.allows(Some(Agent::Claude)));
    }

    #[test]
    fn a_specific_path_wins_and_relative_ones_start_at_the_config_directory() {
        let sound = SoundConfig {
            path: Some("sounds/all.mp3".into()),
            done_path: Some("/media/done.mp3".into()),
            ..SoundConfig::default()
        };
        let config_dir = Path::new("/home/user/.config/herdr");
        assert_eq!(
            sound.path_for(NotificationSound::Done, config_dir),
            Some("/media/done.mp3".into())
        );
        assert_eq!(
            sound.path_for(NotificationSound::Request, config_dir),
            Some("/home/user/.config/herdr/sounds/all.mp3".into())
        );
        assert_eq!(
            SoundConfig::default().path_for(NotificationSound::Done, config_dir),
            None
        );
    }

    #[test]
    fn unusable_sound_files_are_reported_by_key() {
        let config_dir = crate::test_support::TestDir::new("hctui-sound");
        std::fs::write(config_dir.join("ok.mp3"), b"").unwrap();
        std::fs::write(config_dir.join("chime.wav"), b"").unwrap();
        let sound = SoundConfig {
            path: Some("ok.mp3".into()),
            done_path: Some("missing.mp3".into()),
            request_path: Some("chime.wav".into()),
            ..SoundConfig::default()
        };
        let diagnostics = sound.diagnostics(&config_dir);
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(diagnostics[0].starts_with("missing sound file: ui.sound.done_path"));
        assert!(diagnostics[1].starts_with("unsupported sound file format: ui.sound.request_path"));
    }
}
