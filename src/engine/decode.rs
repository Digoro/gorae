//! wsl.exe 출력 디코딩.
//!
//! wsl.exe 자체 메시지(`wsl -l -q`, `wsl --status`, 오류 안내)는 BOM 없는 UTF-16LE로 나온다.
//! `WSL_UTF8=1` 환경변수를 지원하는 WSL에서는 UTF-8로 나온다.
//! 배포판 안 리눅스 프로그램의 출력은 항상 UTF-8 그대로 전달된다.
//! 같은 호출에서도 두 가지가 섞여 들어올 수 있으므로 내용을 보고 인코딩을 판별한다.

/// wsl.exe가 낸 바이트열을 문자열로 바꾼다. 줄바꿈은 `\n`으로 통일하고 NUL은 제거한다.
pub fn decode_wsl_output(bytes: &[u8]) -> String {
    let text = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        decode_utf16le(rest)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if looks_like_utf16le(bytes) {
        decode_utf16le(bytes)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.replace("\r\n", "\n").replace('\r', "\n").replace('\0', "")
}

/// UTF-16LE로 보이는지 판별한다.
///
/// ASCII가 섞인 UTF-16LE는 홀수 위치 바이트가 대부분 0이다. 한글만 있는 UTF-16LE(예: "기본 배포")는
/// 0이 거의 없으므로, 짝수 길이이고 UTF-8로는 유효하지 않으면서 UTF-16으로는 유효한 경우도 UTF-16으로 본다.
fn looks_like_utf16le(bytes: &[u8]) -> bool {
    if bytes.len() < 2 || bytes.len() % 2 != 0 {
        return false;
    }
    let pairs = bytes.len() / 2;
    let odd_zeros = bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
    let even_zeros = bytes.iter().step_by(2).filter(|&&b| b == 0).count();
    // 홀수 위치에 0이 많고 짝수 위치에는 거의 없으면 ASCII 위주의 UTF-16LE다.
    if odd_zeros * 4 >= pairs && even_zeros * 4 < pairs {
        return true;
    }
    if std::str::from_utf8(bytes).is_ok() {
        return false;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16(&units).is_ok()
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// `wsl -l -q` 출력을 배포판 이름 목록으로 바꾼다.
pub fn parse_distro_list(bytes: &[u8]) -> Vec<String> {
    decode_wsl_output(bytes)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    #[test]
    fn decodes_utf16le_without_bom() {
        // 실제 `wsl -l -q` 출력과 같은 형식
        let bytes = utf16le("docker-desktop\r\ngorae\r\n");
        assert_eq!(decode_wsl_output(&bytes), "docker-desktop\ngorae\n");
    }

    #[test]
    fn decodes_korean_only_utf16le() {
        // 실제 `wsl --status` 첫 바이트: 30 AE F8 BC ... ("기본 배포") — 0 바이트가 거의 없다
        let bytes = utf16le("기본 배포: gorae\r\n기본 버전: 2\r\n");
        assert_eq!(&bytes[..4], &[0x30, 0xAE, 0xF8, 0xBC]);
        assert_eq!(decode_wsl_output(&bytes), "기본 배포: gorae\n기본 버전: 2\n");
    }

    #[test]
    fn decodes_korean_utf16le_error_with_code() {
        let msg = "제공된 이름의 배포가 없습니다.\r\n오류 코드: Wsl/Service/WSL_E_DISTRO_NOT_FOUND\r\n";
        let out = decode_wsl_output(&utf16le(msg));
        assert!(out.contains("WSL_E_DISTRO_NOT_FOUND"));
        assert!(out.starts_with("제공된 이름의 배포가 없습니다."));
    }

    #[test]
    fn decodes_utf16le_with_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(utf16le("gorae\r\n"));
        assert_eq!(decode_wsl_output(&bytes), "gorae\n");
    }

    #[test]
    fn decodes_utf8_from_wsl_utf8_mode() {
        let s = "제공된 이름의 배포가 없습니다.\r\n오류 코드: Wsl/Service/WSL_E_DISTRO_NOT_FOUND\r\n";
        assert_eq!(
            decode_wsl_output(s.as_bytes()),
            "제공된 이름의 배포가 없습니다.\n오류 코드: Wsl/Service/WSL_E_DISTRO_NOT_FOUND\n"
        );
    }

    #[test]
    fn decodes_linux_side_utf8_even_length() {
        // 리눅스 쪽 오류는 UTF-8. 짝수 길이여도 UTF-16으로 잘못 읽으면 안 된다.
        let s = "<3>WSL (307 - Relay) ERROR: CreateProcessCommon:881: execvpe(apk) failed: No such file or directory\n";
        let bytes = if s.len() % 2 == 0 { s.to_owned() } else { format!("{s}\n") };
        assert!(decode_wsl_output(bytes.as_bytes()).starts_with("<3>WSL (307 - Relay) ERROR"));
    }

    #[test]
    fn decodes_utf8_korean_path() {
        let s = "/mnt/c/Users/이상훈/test\n";
        assert_eq!(decode_wsl_output(s.as_bytes()), s);
    }

    #[test]
    fn empty_input() {
        assert_eq!(decode_wsl_output(&[]), "");
        assert!(parse_distro_list(&[]).is_empty());
    }

    #[test]
    fn parses_distro_list() {
        let bytes = utf16le("docker-desktop\r\ngorae\r\n\r\n");
        assert_eq!(parse_distro_list(&bytes), vec!["docker-desktop", "gorae"]);
        assert_eq!(parse_distro_list(b"Ubuntu\ngorae\n"), vec!["Ubuntu", "gorae"]);
    }
}
