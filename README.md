<img src="packaging/macos/app-icon.svg" alt="MediFolio" width="96" height="96" />

# MediFolio (Rust + GPUI)

병원·약국 서류(진단서, 소견서, 처방전, 진료비 영수증 등) 사진을 정리해 보험 청구 항목(`summary.yaml`)과 제출용 ZIP 아카이브를 생성하는 **로컬 전용 macOS 데스크탑 앱**입니다.

`../insurance-claim_web`(FastAPI + 웹 UI)를 `rust-anything` 검증을 거쳐 Pure Rust(`edition = "2024"`) + GPUI(`gpui-kit 0.12.0`)로 포팅했습니다.

## 핵심 특징

- **완전한 로컬 프라이버시**:
  - 웹 서버(`0.0.0.0:8321`)를 열지 않습니다. 모든 파일 처리, 썸네일 생성, 분류·추출 파이프라인이 로컬 프로세스 안에서만 동작합니다.
  - 업로드 원본(`uploads/<job_id>/`)과 청구 디렉터리(`claims/YYYY-MM-DD_환자_진단명/` + 상대 심볼릭 링크 + `summary.yaml`)는 `~/Library/Application Support/dev.homin.medi-folio/data/`(또는 사용자가 지정한 로컬 폴더)에 저장되며 Unix `0o700` / `0o600` 권한으로 보호됩니다.
  - 선택적 OpenAI API 키는 `config.json`에 저장하지 않고 **macOS Keychain**(`dev.homin.medi-folio`)에만 저장합니다. `localhost`/`127.0.0.1` 로컬 모델 엔드포인트는 키 없이 동작합니다.
- **이중 AI 비전 연결**:
  - **ACP (Agent Client Protocol · Stdio)**: `../novelist-app` 방식의 `agent-client-protocol = "5.6.1"` 클라이언트로 `Claude Code ACP`, `Codex ACP`, `Gemini CLI ACP`, 사용자 정의 ACP 에이전트 연결 및 모델 조회·선택을 지원합니다. 에이전트는 **읽기 전용(`write_text_file` 비활성)** 및 해당 작업 폴더로만 제한됩니다.
  - **OpenAI 호환 Vision API (HTTP)**: Ollama, LM Studio, LiteLLM, vLLM 또는 BYOK 엔드포인트 지원.
- **macOS 네이티브 UX (GPUI)**:
  - 창 어디에나 이미지 드래그&드랍(JPG, PNG, WebP, HEIC/HEIF, BMP, TIFF 지원 — HEIC는 macOS `/usr/bin/sips`로 네이티브 디코딩).
  - KCD 질병분류코드 자동 한국어 병기 및 칩 UI, 라이트박스 갤러리(`←`/`→`/`Esc`), `summary.yaml` 상세 편집·클립보드 복사, 심볼릭 링크 역참조 + JPEG 변환 ZIP 내보내기.
- **macOS 앱 아이콘 & 서명/설치 (`Makefile`)**:
  - `packaging/macos/app-icon.svg` -> `AppIcon.icns`, `codesign` + `DMG`/`.app` 패키징 및 `/Applications` 설치 지원.

## 설치 (Homebrew)

Homebrew 6+는 비공식 탭의 Ruby 코드를 평가하기 전에 [tap trust](https://docs.brew.sh/Tap-Trust)가 필요합니다. 한 줄 설치(해당 cask만 신뢰)를 권장합니다.

```sh
brew install --cask suapapa/tools/medi-folio
```

탭을 먼저 추가해 설치하는 경우:

```sh
brew tap suapapa/tools
brew trust --cask suapapa/tools/medi-folio
brew install --cask medi-folio
```

업데이트:

```sh
brew upgrade --cask suapapa/tools/medi-folio
```

`v*` 태그를 push하면 GitHub Actions가 DMG를 빌드·공증하고 [`suapapa/homebrew-tools`](https://github.com/suapapa/homebrew-tools)의 `Casks/medi-folio.rb`를 갱신합니다.

## 실행 및 빌드

```sh
make dev           # 디버그 실행 (cargo run -p claim-app)
make check         # rustfmt + clippy (-D warnings)
make test          # 워크스페이스 단위 테스트
make app           # Release 빌드 + dist/MediFolio.app 번들 및 서명
make install       # /Applications/MediFolio.app 설치
make package       # .app 서명 + .dmg 생성
make signing-info  # 사용 가능한 Apple 서명 인증서 확인
```

헤드리스 자체 검증:

```sh
cargo run -p claim-app -- --version
cargo run -p claim-app -- --self-test
```

## 워크스페이스 구조

```text
medi-folio/
├── .github/workflows/release.yml   # Tag `v*` 릴리스 빌드·공증 및 homebrew-tools cask 갱신
├── Cargo.toml
├── Makefile
├── packaging/macos/                # app-icon.svg, AppIcon.icns, Info.plist.in, Entitlements.plist
├── scripts/
│   ├── generate-icon.sh
│   └── update-homebrew-cask.sh     # suapapa/homebrew-tools Casks/medi-folio.rb 갱신
├── crates/
│   ├── claim-domain/         # 순수 도메인 로직 (KCD, JSON 추출, 날짜/슬러그/정규화, 프롬프트, summary.yaml)
│   ├── claim-core/           # 로컬 볼트, HEIC/이미지 파이프라인, Keychain, ACP v1, OpenAI Vision, ClaimEngine
│   └── claim-app/            # GPUI + gpui-kit 0.12.0 데스크탑 앱 (binary: medi-folio)
└── rust/                     # rust-anything 포팅 기록 및 PyO3 검증 유닛 (kcd-rs, vision-rs)
```

## 라이선스

[MIT License](LICENSE)
