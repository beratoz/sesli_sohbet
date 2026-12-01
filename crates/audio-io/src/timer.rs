//! Windows zamanlayıcı çözünürlüğü.
//!
//! Windows'un varsayılan zamanlayıcı adımı ~15,6 ms. Ses hattı 10 ms'lik tick'lerle
//! çalıştığı için bu adımla tick'ler 15–16 ms'de bir gelir; hoparlör tamponu da bu
//! boşluğu kapatacak kadar büyük tutulmak zorunda kalır. `timeBeginPeriod(1)` adımı
//! 1 ms'ye indirir. Windows 10 2004'ten beri bu ayar yalnızca bu süreci etkiler.
//! Tarayıcılar ve oyunlar da aynısını yapar; maliyeti ihmal edilebilir.

/// Yaşadığı sürece zamanlayıcı adımı 1 ms'dir.
pub struct TimerResolution {
    #[cfg(windows)]
    active: bool,
}

impl TimerResolution {
    pub fn request() -> Self {
        #[cfg(windows)]
        {
            // SAFETY: timeBeginPeriod yalnızca bir tamsayı alır; başarısız olursa
            // TIMERR_NOCANDO döner ve hiçbir şey değişmez.
            let ok = unsafe { windows_sys::Win32::Media::timeBeginPeriod(1) } == 0;
            if !ok {
                tracing::debug!("could not raise the timer resolution");
            }
            Self { active: ok }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }
}

impl Drop for TimerResolution {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.active {
            // SAFETY: başarılı her timeBeginPeriod çağrısı tam bir timeEndPeriod ile
            // eşlenmelidir; `active` bunu garanti eder.
            unsafe { windows_sys::Win32::Media::timeEndPeriod(1) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requesting_and_releasing_is_harmless() {
        let first = TimerResolution::request();
        let second = TimerResolution::request();
        drop(first);
        drop(second);
    }
}
