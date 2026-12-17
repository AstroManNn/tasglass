use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default)]
pub struct AudioSnapshot {
    pub output_volume: f32,
    pub output_muted: bool,
    pub current_output_name: String,
    pub output_devices: Vec<AudioDeviceInfo>,
    pub mic_volume: f32,
    pub mic_muted: bool,
    pub current_mic_name: String,
    pub input_devices: Vec<AudioDeviceInfo>,
}

pub fn get_audio_snapshot() -> AudioSnapshot {
    #[cfg(target_os = "windows")]
    {
        if let Ok(snap) = read_audio_snapshot_win32() {
            return snap;
        }
    }
    AudioSnapshot {
        output_volume: 0.65,
        output_muted: false,
        current_output_name: "Динамики".to_string(),
        output_devices: Vec::new(),
        mic_volume: 0.80,
        mic_muted: false,
        current_mic_name: "Микрофон".to_string(),
        input_devices: Vec::new(),
    }
}

pub fn set_master_volume(scalar: f32) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        return set_endpoint_volume(true, scalar.clamp(0.0, 1.0));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = scalar;
        Ok(())
    }
}

pub fn set_master_mute(muted: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        return set_endpoint_mute(true, muted);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = muted;
        Ok(())
    }
}

pub fn set_mic_volume(scalar: f32) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        return set_endpoint_volume(false, scalar.clamp(0.0, 1.0));
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = scalar;
        Ok(())
    }
}

pub fn set_mic_mute(muted: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        return set_endpoint_mute(false, muted);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = muted;
        Ok(())
    }
}

pub fn set_default_audio_device(device_id: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        return switch_default_endpoint_win32(device_id);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = device_id;
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod win32_audio {
    use super::{AudioDeviceInfo, AudioSnapshot};
    use windows::core::{interface, GUID, HRESULT, HSTRING, PCWSTR};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole,
        IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
        STGM_READ,
    };

    // Стандартный COM-интерфейс PolicyConfig для переключения аудиоустройств в Windows
    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: windows::core::IUnknown {
        fn get_mix_format(&self) -> HRESULT;
        fn get_device_format(&self) -> HRESULT;
        fn reset_device_format(&self) -> HRESULT;
        fn set_device_format(&self) -> HRESULT;
        fn get_processing_period(&self) -> HRESULT;
        fn set_processing_period(&self) -> HRESULT;
        fn get_share_mode(&self) -> HRESULT;
        fn set_share_mode(&self) -> HRESULT;
        fn get_property_value(&self) -> HRESULT;
        fn set_property_value(&self) -> HRESULT;
        fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> HRESULT;
        fn set_endpoint_visibility(&self) -> HRESULT;
    }

    unsafe fn ensure_com() {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    unsafe fn device_friendly_name(dev: &IMMDevice) -> String {
        if let Ok(store) = dev.OpenPropertyStore(STGM_READ) {
            if let Ok(prop) = store.GetValue(&PKEY_Device_FriendlyName) {
                if let Ok(pw) = PropVariantToStringAlloc(&prop) {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const _));
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
        }
        "Аудиоустройство".to_string()
    }

    unsafe fn device_id_str(dev: &IMMDevice) -> String {
        if let Ok(pw) = dev.GetId() {
            let s = pw.to_string().unwrap_or_default();
            CoTaskMemFree(Some(pw.0 as *const _));
            return s;
        }
        String::new()
    }

    unsafe fn enumerate_flow(
        enumerator: &IMMDeviceEnumerator,
        flow: EDataFlow,
    ) -> (Vec<AudioDeviceInfo>, String) {
        let default_id = enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .map(|d| device_id_str(&d))
            .unwrap_or_default();

        let mut list = Vec::new();
        let mut current_name = String::new();

        if let Ok(col) = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) {
            let count = col.GetCount().unwrap_or(0);
            for i in 0..count {
                if let Ok(dev) = col.Item(i) {
                    let id = device_id_str(&dev);
                    let name = device_friendly_name(&dev);
                    let is_default = !default_id.is_empty() && id == default_id;
                    if is_default {
                        current_name = name.clone();
                    }
                    list.push(AudioDeviceInfo {
                        id,
                        name,
                        is_default,
                    });
                }
            }
        }
        (list, current_name)
    }

    pub fn read_audio_snapshot_win32() -> anyhow::Result<AudioSnapshot> {
        unsafe {
            ensure_com();
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;

            let (output_devices, current_output_name) = enumerate_flow(&enumerator, eRender);
            let (input_devices, current_mic_name) = enumerate_flow(&enumerator, eCapture);

            let (output_volume, output_muted) = match enumerator.GetDefaultAudioEndpoint(eRender, eConsole) {
                Ok(dev) => {
                    let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
                    (
                        ep.GetMasterVolumeLevelScalar().unwrap_or(0.5),
                        ep.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                    )
                }
                Err(_) => (0.5, false),
            };

            let (mic_volume, mic_muted) = match enumerator.GetDefaultAudioEndpoint(eCapture, eConsole) {
                Ok(dev) => {
                    if let Ok(ep) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        (
                            ep.GetMasterVolumeLevelScalar().unwrap_or(0.75),
                            ep.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                        )
                    } else {
                        (0.75, false)
                    }
                }
                Err(_) => (0.75, false),
            };

            Ok(AudioSnapshot {
                output_volume,
                output_muted,
                current_output_name: if current_output_name.is_empty() {
                    "Нет устройства вывода".to_string()
                } else {
                    current_output_name
                },
                output_devices,
                mic_volume,
                mic_muted,
                current_mic_name: if current_mic_name.is_empty() {
                    "Нет микрофона".to_string()
                } else {
                    current_mic_name
                },
                input_devices,
            })
        }
    }

    pub fn set_endpoint_volume(is_output: bool, scalar: f32) -> anyhow::Result<()> {
        unsafe {
            ensure_com();
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let flow = if is_output { eRender } else { eCapture };
            let dev = enumerator.GetDefaultAudioEndpoint(flow, eConsole)?;
            let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
            ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null())?;
        }
        Ok(())
    }

    pub fn set_endpoint_mute(is_output: bool, muted: bool) -> anyhow::Result<()> {
        unsafe {
            ensure_com();
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let flow = if is_output { eRender } else { eCapture };
            let dev = enumerator.GetDefaultAudioEndpoint(flow, eConsole)?;
            let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
            ep.SetMute(muted, std::ptr::null())?;
        }
        Ok(())
    }

    pub fn switch_default_endpoint_win32(device_id: &str) -> anyhow::Result<()> {
        unsafe {
            ensure_com();
            let policy: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
            let wid = HSTRING::from(device_id);
            let pw = PCWSTR(wid.as_ptr());
            let _ = policy.set_default_endpoint(pw, eConsole);
            let _ = policy.set_default_endpoint(pw, eMultimedia);
            let _ = policy.set_default_endpoint(pw, eCommunications);
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
use win32_audio::{
    read_audio_snapshot_win32, set_endpoint_mute, set_endpoint_volume, switch_default_endpoint_win32,
};
