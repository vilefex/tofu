//! InnerTube client identities.
//!
//! This is the one place that needs attention when YouTube tightens its rules.
//! Only clients that hand out ready-to-use stream URLs (no JavaScript signature
//! solving) are listed. Reference: yt-dlp `extractor/youtube/_base.py`.

pub struct Client {
    pub name: &'static str,
    pub id: &'static str,
    pub version: &'static str,
    pub user_agent: &'static str,
    /// (field, value) pairs added to `context.client`.
    pub extra: &'static [(&'static str, &'static str)],
}

pub const WEB: Client = Client {
    name: "WEB",
    id: "1",
    version: "2.20260708.00.00",
    user_agent:
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0 Safari/537.36",
    extra: &[],
};

const VISIONOS: Client = Client {
    name: "VISIONOS",
    id: "101",
    version: "1.02",
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    extra: &[("deviceMake", "Apple"), ("deviceModel", "RealityDevice17,1"), ("osName", "visionOS"), ("osVersion", "26.5.23O471")],
};

const ANDROID_VR: Client = Client {
    name: "ANDROID_VR",
    id: "28",
    version: "1.65.10",
    user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
    extra: &[("deviceMake", "Oculus"), ("deviceModel", "Quest 3"), ("osName", "Android"), ("osVersion", "12L")],
};

const IOS: Client = Client {
    name: "IOS",
    id: "5",
    version: "21.26.4",
    user_agent: "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
    extra: &[
        ("deviceMake", "Apple"),
        ("deviceModel", "iPhone16,2"),
        ("osName", "iPhone"),
        ("osVersion", "18.3.2.22D82"),
    ],
};

const ANDROID: Client = Client {
    name: "ANDROID",
    id: "3",
    version: "21.26.364",
    user_agent: "com.google.android.youtube/21.26.364 (Linux; U; Android 11) gzip",
    extra: &[("osName", "Android"), ("osVersion", "11")],
};

/// Tried in order until one returns streams that actually download.
pub const PLAYER_CLIENTS: &[Client] = &[VISIONOS, ANDROID_VR, IOS, ANDROID];
