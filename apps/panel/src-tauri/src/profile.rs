//! Only switch folders on a rapid reopen or WebView2 ERROR_BUSY.
//! No profile deletion, no changes to user browser settings.
const SLOTS: [&str; 4] = ["WebView2", "WebView2-1", "WebView2-2", "WebView2-3"];

pub fn open<T, E: std::fmt::Display>(
    slot: usize,
    mut create: impl FnMut(&str) -> Result<T, E>,
    testing: bool,
) -> Result<T, E> {
    let first = slot % SLOTS.len();
    for offset in 0..SLOTS.len() {
        let name = SLOTS[(first + offset) % SLOTS.len()];
        match create(name) {
            Err(e) if e.to_string().contains("0x800700AA") => {
                if testing {
                    eprintln!("Profile busy: {name}");
                }
            }
            result => return result,
        }
    }
    // Give a closing runtime one last chance to release the oldest candidate.
    std::thread::sleep(std::time::Duration::from_millis(250));
    create(SLOTS[first])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_retry_busy_and_wrap_within_the_same_four_profiles() {
        let mut attempts = Vec::new();
        let result = open(
            3,
            |name| {
                attempts.push(name.to_owned());
                if attempts.len() < 3 {
                    Err("HRESULT(0x800700AA)")
                } else {
                    Ok(())
                }
            },
            false,
        );
        assert!(result.is_ok());
        assert_eq!(attempts, ["WebView2-3", "WebView2", "WebView2-1"]);
        let mut count = 0;
        let error = open(
            0,
            |_| {
                count += 1;
                Err::<(), _>("missing runtime")
            },
            false,
        );
        assert_eq!(error, Err("missing runtime"));
        assert_eq!(count, 1);
    }

    #[test]
    fn sustained_contention_is_bounded() {
        let mut count = 0;
        let result = open(
            usize::MAX,
            |_| {
                count += 1;
                Err::<(), _>("0x800700AA")
            },
            false,
        );
        assert_eq!(result, Err("0x800700AA"));
        assert_eq!(count, 5);
    }
}
