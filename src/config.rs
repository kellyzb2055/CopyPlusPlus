use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const LANGUAGES_FROM: &[&str] = &[
    "检测语言",
    "中文",
    "英语",
    "日语",
    "法语",
    "德语",
    "俄语",
    "韩语",
    "繁体中文",
];

pub const LANGUAGES_TO: &[&str] = &[
    "中文",
    "英语",
    "日语",
    "法语",
    "德语",
    "俄语",
    "韩语",
    "繁体中文",
];

pub const ENGINES: &[&str] = &["谷歌翻译", "百度翻译", "DeepL"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Merge line breaks (PDF/CAJ).
    pub merge_lines: bool,
    /// Remove ASCII spaces.
    pub remove_spaces: bool,
    /// Convert full-width characters to half-width via Unicode NFKC.
    pub full_to_half: bool,
    /// Enable translation after text processing.
    pub translate: bool,
    /// Open a new popup window for every translation instead of reusing one.
    pub many_popups: bool,
    /// Register auto-start in HKCU Run registry key.
    pub auto_start: bool,
    /// Show translation result in a popup window.
    pub show_popup: bool,
    /// Keep original text in clipboard when translating.
    pub copy_original: bool,
    /// Source language index into `LANGUAGES_FROM`.
    pub from_index: usize,
    /// Target language index into `LANGUAGES_TO`.
    pub to_index: usize,
    /// Translation engine index into `ENGINES` (0=Google, 1=Baidu, 2=DeepL).
    pub engine_index: usize,
    /// Enable global Ctrl+C+C shortcut.
    pub shortcut_enabled: bool,
    /// Preserve newline after Chinese period '。'.
    pub remain_chinese: bool,
    /// Preserve newline after English period '.'.
    pub remain_english: bool,
    /// Baidu Translate AppID (user-supplied).
    pub baidu_app_id: String,
    /// Baidu Translate SecretKey (user-supplied).
    pub baidu_secret_key: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            merge_lines: true,
            remove_spaces: false,
            full_to_half: false,
            translate: false,
            many_popups: false,
            auto_start: false,
            show_popup: true,
            copy_original: false,
            from_index: 0,
            to_index: 0,
            engine_index: 0,
            shortcut_enabled: true,
            remain_chinese: true,
            remain_english: true,
            baidu_app_id: String::new(),
            baidu_secret_key: String::new(),
        }
    }
}

impl AppConfig {
    pub fn from_lang_name(&self) -> &'static str {
        LANGUAGES_FROM
            .get(self.from_index)
            .copied()
            .unwrap_or("检测语言")
    }

    pub fn to_lang_name(&self) -> &'static str {
        LANGUAGES_TO.get(self.to_index).copied().unwrap_or("中文")
    }

    #[cfg(test)]
    pub fn engine_name(&self) -> &'static str {
        ENGINES.get(self.engine_index).copied().unwrap_or("谷歌翻译")
    }

    pub fn config_path() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return PathBuf::from(appdata).join("CopyPlusPlus").join("config.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("CopyPlusPlus")
                .join("config.json");
        }
        PathBuf::from("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(data) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&data) {
                cfg.sanitize();
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("serialize config failed: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("write config failed: {e}"))
    }

    fn sanitize(&mut self) {
        if self.from_index >= LANGUAGES_FROM.len() {
            self.from_index = 0;
        }
        if self.to_index >= LANGUAGES_TO.len() {
            self.to_index = 0;
        }
        if self.engine_index >= ENGINES.len() {
            self.engine_index = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.merge_lines, true);
        assert_eq!(decoded.shortcut_enabled, true);
        assert_eq!(decoded.from_lang_name(), "检测语言");
        assert_eq!(decoded.to_lang_name(), "中文");
        assert_eq!(decoded.engine_name(), "谷歌翻译");
    }

    #[test]
    fn out_of_range_indices_sanitized() {
        let mut cfg = AppConfig {
            from_index: 99,
            to_index: 99,
            engine_index: 99,
            ..Default::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.from_index, 0);
        assert_eq!(cfg.to_index, 0);
        assert_eq!(cfg.engine_index, 0);
    }
}
