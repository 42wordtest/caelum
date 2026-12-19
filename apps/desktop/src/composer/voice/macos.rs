use block2::RcBlock;
use objc2::{
    class, msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSBundle, NSDictionary, NSError, NSNumber, NSString, NSURL};
use std::path::Path;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
    static AVFormatIDKey: &'static NSString;
    static AVSampleRateKey: &'static NSString;
    static AVNumberOfChannelsKey: &'static NSString;
    static AVLinearPCMBitDepthKey: &'static NSString;
}

pub(in crate::composer::voice) struct Capture(Retained<AnyObject>);

const DENIED: &str = "Allow Caelum in System Settings → Privacy & Security → Microphone.";

pub(in crate::composer::voice) fn permission(request: bool) -> Result<bool, &'static str> {
    if !NSBundle::mainBundle()
        .bundlePath()
        .to_string()
        .ends_with(".app")
    {
        return Err("Launch Caelum as an app to use the microphone.");
    }
    // AVCaptureDevice reports AVAuthorizationStatus as an NSInteger. Poll the
    // status so a late permission grant cannot start a discarded recording.
    unsafe {
        let device = class!(AVCaptureDevice);
        let status: isize = msg_send![device, authorizationStatusForMediaType: AVMediaTypeAudio];
        match status {
            0 => {
                if request {
                    let reply = RcBlock::new(|_: Bool| {});
                    let _: () = msg_send![device, requestAccessForMediaType: AVMediaTypeAudio, completionHandler: &*reply];
                }
                Ok(false)
            }
            3 => Ok(true),
            _ => Err(DENIED),
        }
    }
}

impl Capture {
    pub(in crate::composer::voice) fn start(path: &Path) -> Result<Self, &'static str> {
        let url = NSURL::fileURLWithPath(&NSString::from_str(
            path.to_str().ok_or("Invalid audio path.")?,
        ));
        // AVAudioRecorder owns the microphone and writes mono 16-bit PCM.
        unsafe {
            let settings = NSDictionary::from_slices(
                &[
                    AVFormatIDKey,
                    AVSampleRateKey,
                    AVNumberOfChannelsKey,
                    AVLinearPCMBitDepthKey,
                ],
                &[
                    &*NSNumber::new_u32(u32::from_be_bytes(*b"lpcm")),
                    &*NSNumber::new_f64(16000.),
                    &*NSNumber::new_i32(1),
                    &*NSNumber::new_i32(16),
                ],
            );
            let recorder: Allocated<AnyObject> = msg_send![class!(AVAudioRecorder), alloc];
            let recorder: Option<Retained<AnyObject>> = msg_send![recorder, initWithURL: &*url, settings: &*settings, error: std::ptr::null_mut::<*mut NSError>()];
            let recorder = recorder.ok_or("Cannot open the microphone.")?;
            let started: bool = msg_send![&*recorder, recordForDuration: 300.0_f64];
            started
                .then_some(Self(recorder))
                .ok_or("Cannot start recording. Check your microphone.")
        }
    }

    pub(in crate::composer::voice) fn recording(&mut self) -> Result<bool, &'static str> {
        Ok(unsafe { msg_send![&*self.0, isRecording] })
    }

    pub(in crate::composer::voice) fn stop(&mut self) {
        unsafe { msg_send![&*self.0, stop] }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
