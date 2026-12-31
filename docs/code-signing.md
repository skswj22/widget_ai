# 코드 서명 조사

2026-12-31에 조사한 결과다. 설치 파일과 실행 파일에는 아직 서명이 없고, 어느 곳에도 신청하지 않았다. 가격과 조건은 바뀔 수 있으므로 신청하기 전에 원문을 다시 확인한다.

## 결론

- 지금은 서명 없이 배포한다.
- 저장소를 만든 지 6개월이 지나는 2027년 6월 말 이후에 OSSign과 SignPath Foundation 신청을 다시 검토한다. 둘 다 공개된 자동 빌드와 사용자층을 본다.
- 그 전에 서명이 필요해지면 Certum 오픈소스 인증서를 먼저 검토한다.

## 방법 비교

| 방법 | 비용 | 지금 가능한가 | 확인한 조건 |
| --- | --- | --- | --- |
| [SignPath Foundation](https://signpath.org/terms) | 무료 | 어려움 | 확인할 수 있는 평판 필요. 게시자는 SignPath Foundation으로 표시 |
| [OSSign](https://ossign.org/) | 무료 | 불가 | 신청이 밀려 접수 중단. 계정과 프로젝트 모두 6개월 이상 활동, 공개 자동 빌드, 사용자층 필요 |
| [Certum 오픈소스](https://support.certum.eu/en/code-signing-required-documents/) | 클라우드형 1년 약 58달러 | 신청 가능 | 개인만 발급. 신분 확인 필요. 공개 정보에서 프로젝트를 찾을 수 있어야 함. 인증서에 실명이 표시될 수 있음 |
| [Microsoft Store](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)(MSIX) | 무료 | 앱 수정 필요 | Microsoft가 심사 후 다시 서명 |
| Microsoft Artifact Signing | 월 9.99달러 | 불가 | 개인은 미국과 캐나다만 가능 |
| 국내 업체 | 1년 34만 원부터 | 개인은 어려움 | [한국전자인증](https://www.crosscert.com/symantec/02_1_04.jsp)은 34만 원부터, [유서트](https://www.ucert.co.kr/codesign/process)는 47만 6천 원부터이며 둘 다 사업자등록증 기준. [시큐어사인](https://www.sslcert.co.kr/products/CodeSigning)은 45만 원부터이고 개인 발급 여부는 미확인 |

KISA와 NIPA를 포함해 국내에서 오픈소스에 무료로 서명해 주는 기관은 찾지 못했다.

## 서명의 효과와 한계

- 서명하면 게시자 이름이 표시되고, 쌓인 평판이 다음 버전으로 이어질 수 있다. 서명 없는 파일은 버전마다 평판을 새로 쌓는다.
- 서명해도 SmartScreen 경고가 바로 사라지지는 않는다. Microsoft는 정해진 기준 없이 [몇 주와 수백 번의 설치](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)가 필요할 수 있다고 설명한다. 비싼 EV 인증서도 마찬가지다.
- 스마트 앱 컨트롤이 켜진 PC에서는 서명 없는 실행 파일이 막힐 수 있다. 앱 안의 업데이트로 받은 파일도 해당한다.

## SignPath Foundation

### 신청을 미루는 이유

조건 문서는 실행 프로그램에 확인할 수 있는 평판을 요구한다. [공개된 거절 사례](https://github.com/daqifi/daqifi-desktop/issues/659)에 따르면 별·포크·기여자 수, 외부 글, 꾸준한 사용자 활동을 본다. 거절된 뒤에도 다시 신청할 수 있다.

| 대상 | GitHub 별 수(2026-12-31) |
| --- | --- |
| 거절을 공개한 프로젝트 7곳 | 0~10개 |
| SignPath 프로젝트 목록에 있는 저장소 383곳 | 중앙값 934개, 100개 미만 34곳 |
| widget_ai | 2개 |

목록의 별 수는 승인 당시가 아니라 조사 시점의 값이다. 공식 합격선과 심사 기간은 공개되지 않았다.

### 준비 상태

| 조건 | 상태 |
| --- | --- |
| OSI 라이선스, 공개 릴리스, 제거 기능 | 충족 |
| 실행 파일의 제품 이름과 버전 통일 | 충족. 1.11.0의 실행 파일 2개와 설치 파일 모두 `widget_ai`, `1.11.0` |
| GitHub와 SignPath의 다중 인증 | 미확인 |
| README와 다운로드 페이지의 "Code signing policy" | 없음. SignPath 안내 문구, 담당자 역할, 개인정보 안내 필요 |
| 개인정보 안내 | 없음. 앱이 하루 한 번 GitHub에서 새 버전을 확인하고 각 도구의 한도를 조회하므로, 사용자가 요청하지 않으면 통신하지 않는다는 예시 문장은 그대로 쓸 수 없음 |
| GitHub Actions 빌드 | 없음. 현재 빌드 환경은 개발 PC에 맞춰져 있어 GitHub의 Windows 환경에서 새로 확인해야 함 |
| 저장소 소개와 토픽 | 없음 |

[신청 양식](https://signpath.org/apply)의 필수 항목은 프로젝트 이름, 저장소와 홈페이지 주소, 한 줄 소개, 분류, 설명, 평판 자료, 빌드 방식, 신청자 이름과 이메일, 알게 된 경로, 행동 강령 동의다.

### 승인 후 GitHub 설정

[SignPath의 GitHub 연동 문서](https://docs.signpath.io/trusted-build-systems/github)를 따른다.

1. SignPath 조직에 `GitHub.com` 빌드 시스템을 추가하고 프로젝트와 연결한다.
2. API 토큰을 GitHub Secrets에 `SIGNPATH_API_TOKEN`으로 저장한다.
3. GitHub이 제공하는 빌드 컴퓨터에서 빌드하고 `actions/upload-artifact`로 서명할 파일을 올린다.
4. `signpath/github-action-submit-signing-request`로 서명을 요청한다. 기본 대기 시간은 600초이므로 사람이 승인할 시간을 고려해 늘린다.

### Tauri 서명 순서

1. `tauri build --no-bundle`로 실행 파일만 만든다.
2. `widget_ai.exe`와 `widget-statusline.exe`에 서명한다.
3. `tauri bundle --bundles nsis --no-binary-patching --no-sign`으로 설치 파일을 만든다.
4. 설치 파일에 서명한다.
5. 서명을 확인하고 서명된 파일을 릴리스에 올린다.

- `--no-binary-patching`을 빼면 Tauri가 묶는 과정에서 실행 파일을 고쳐 앞서 한 서명이 깨진다. 현재 쓰는 tauri-cli 2.13.1에 이 옵션이 있다.
- 앱은 GitHub 릴리스 파일의 SHA-256으로 업데이트를 확인하므로, 서명을 마친 뒤에 파일을 올려야 한다.
- SignPath는 릴리스마다 사람이 직접 승인해야 한다. 이 순서에서는 승인이 두 번 필요할 수 있다.
- 다른 Tauri 프로젝트의 기록에 따르면 이 방식에서는 NSIS 제거 프로그램이 서명되지 않는다.

이 순서는 문서와 다른 프로젝트의 기록을 바탕으로 정리한 것이며, 이 저장소에서 실행해 보지는 않았다.

## Microsoft Store로 낼 때 바꿀 점

- MSIX 패키지를 따로 만들어야 한다. EXE 설치 파일로 올리려면 직접 서명해야 한다.
- 업데이트는 스토어가 맡으므로 앱 안의 업데이트 기능을 스토어판에서 빼야 한다.
- Windows 시작 시 실행과 Claude 상태줄 연동이 MSIX에서도 동작하는지 확인해야 한다.
- 다른 회사의 로고를 쓰는 점이 심사에서 문제가 될 수 있다.
