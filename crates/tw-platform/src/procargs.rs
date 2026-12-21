//! Parser for the `KERN_PROCARGS2` buffer.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

/// Extracts argv from a `KERN_PROCARGS2` buffer: argc, exec path, padding, then argv.
pub fn parse_procargs2(buf: &[u8]) -> Vec<String> {
    let Some(head) = buf.get(..4) else {
        return Vec::new();
    };
    let argc = i32::from_ne_bytes([head[0], head[1], head[2], head[3]]).max(0) as usize;
    let mut rest = &buf[4..];
    // Skip the executable path, then the NUL padding after it.
    let path_end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
    rest = &rest[path_end..];
    let pad = rest.iter().take_while(|&&b| b == 0).count();
    rest = &rest[pad..];
    rest.split(|&b| b == 0)
        .take(argc)
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_argv_and_ignores_env() {
        let mut buf = 3i32.to_ne_bytes().to_vec();
        buf.extend_from_slice(b"/usr/bin/python3\0\0\0python3\0scrape.py\0--x\0HOME=/h\0");
        assert_eq!(parse_procargs2(&buf), ["python3", "scrape.py", "--x"]);
    }

    #[test]
    fn short_buffer_is_empty() {
        assert!(parse_procargs2(&[1, 0]).is_empty());
    }
}
