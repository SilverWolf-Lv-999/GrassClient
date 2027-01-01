use super::client::{QrPoll, Session, generate_qr, poll_qr};
use qrcode::{QrCode, types::Color};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};

pub(super) enum LoginUpdate {
    Qr { dark: Vec<bool>, width: usize },
    Status(String),
    Success(Session),
    Expired,
    Failed(String),
}

fn matrix(url: &str) -> Result<(Vec<bool>, usize), String> {
    let code = QrCode::new(url.as_bytes()).map_err(|error| error.to_string())?;
    let width = code.width();
    let dark = code
        .to_colors()
        .into_iter()
        .map(|color| color == Color::Dark)
        .collect();
    Ok((dark, width))
}

pub(super) fn start(token: Arc<AtomicBool>, sender: Sender<LoginUpdate>) {
    crate::utility::sound_utility::media_thread("Grass-AutoReply-Login", move || {
        let result = (|| -> Result<(), String> {
            let (url, key) = generate_qr()?;
            let (dark, width) = matrix(&url)?;
            let _ = sender.send(LoginUpdate::Qr { dark, width });
            let deadline = Instant::now() + Duration::from_secs(180);
            let mut scanned = false;
            while token.load(Relaxed) && Instant::now() < deadline {
                thread::sleep(Duration::from_secs(2));
                if !token.load(Relaxed) {
                    return Ok(());
                }
                match poll_qr(&key)? {
                    QrPoll::Waiting => {}
                    QrPoll::Scanned if !scanned => {
                        scanned = true;
                        let _ = sender.send(LoginUpdate::Status(
                            "Scanned. Confirm login in the Bilibili app.".into(),
                        ));
                    }
                    QrPoll::Scanned => {}
                    QrPoll::Expired => {
                        let _ = sender.send(LoginUpdate::Expired);
                        return Ok(());
                    }
                    QrPoll::Success(session) => {
                        let _ = sender.send(LoginUpdate::Success(session));
                        return Ok(());
                    }
                }
            }
            if token.load(Relaxed) {
                let _ = sender.send(LoginUpdate::Expired);
            }
            Ok(())
        })();
        if let Err(error) = result
            && token.load(Relaxed)
        {
            let _ = sender.send(LoginUpdate::Failed(error));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_matrix_is_square_and_has_dark_modules() {
        let (dark, width) = matrix("https://example.com/login").unwrap();
        assert_eq!(dark.len(), width * width);
        assert!(dark.iter().any(|cell| *cell));
    }
}
