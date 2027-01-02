# OpenPencil 조사 기록

비교 대상은 OpenPencil 0.19.0이다. npm 패키지 `@open-pencil/core` 0.19.0과 소스 커밋 `67542b8ea4c1311acab0dc5c2ff3a8d8a0c34294`를 함께 확인했다. 기능별 원본 위치와 이식 상태는 `FEATURE-PARITY.md`에 있다. 이 문서는 구조와 동작 방식을 적는다. 시험 파일은 2,760개이고, 이 조사에서 원본 시험 전체를 실행하지는 않았다.

## 패키지

| 패키지 | 소스 줄 수 | 역할 | 라이선스 |
|---|---|---|---|
| `packages/core` | 157,989 | 편집 명령, 캔버스 그리기, 파일 입출력, 도구 | MIT |
| `packages/scene-graph` | 43,011 | 문서 모델, 배치 값, 도형, 실행 취소 | MIT |
| `packages/fig` | 23,964 | Figma 레코드와 문서 모델 사이의 변환 | MIT |
| `packages/kiwi` | 2,794 | Kiwi 형식과 `.fig` 컨테이너 | MIT |
| `packages/vue` | 44,317 | 편집기 화면의 동작 | MIT |
| `src` | 192,145 | 앱 화면, AI 대화, 클라우드 접속 | MIT(아래 예외) |
| `packages/collab` | 4,175 | Yjs 기반 실시간 협업 | MIT |
| `packages/cloud` | 43,206 | 클라우드 서버 | Apache-2.0(`contract`, `client`는 MIT) |
| `packages/dom-css`, `packages/html-engine` | 27,778 | HTML·CSS 변환 | MIT |
| `packages/design-jsx` | 12,628 | JSX로 쓰는 디자인 | MIT |
| `packages/mcp`, `packages/cli` | 11,402 | MCP 서버와 명령줄 | MIT |
| `packages/pen`, `sketch`, `drawio`, `mermaid`, `pixso` | 7,976 | 다른 형식 가져오기 | MIT(`mermaid/src/upstream`은 Mermaid의 MIT) |
| `packages/embed`, `comark`, `emit`, `std`, `theme`, `oxlint-plugin`, `harness`, `demos`, `feedback`, `docs` | 세지 않음 | 다른 페이지에 넣는 뷰어와 개발·배포용 보조 코드 | MIT |
| `packages/taffy`, `packages/canvaskit` | 배포물 | WebAssembly로 만든 배치 엔진과 Skia | MIT, 원 프로젝트의 라이선스 |

`src/cloud`, `src/app/cloud-portal`, `src/components/cloud-portal`, `src/theme/cloud-portal`, `src/views/cloud`, `pages/cloud.html`, `vite/cloud-site.ts`, `vite/metrics.ts`는 Apache-2.0이다. 근거는 원본의 `REUSE.toml`이다.

## 동작 방식

| 항목 | OpenPencil | Inkplane |
|---|---|---|
| 내부 문서 | TypeScript 객체 그래프를 직접 수정하고 변경 기록을 남긴다 | 공유 노드(`Arc<Node>`)를 트랜잭션으로 교체한다. 바뀌지 않은 노드는 복사하지 않는다 |
| 공개 API | `Editor`, `SceneGraph`, Figma 플러그인 API 호환 계층, 도구 등록부 | 이름과 JSON으로 부르는 명령 하나(`Session::call`)를 편집기·CLI·MCP가 함께 쓴다 |
| 렌더링 | CanvasKit(Skia WebAssembly, GPU) | vello_cpu(Rust, CPU와 SIMD) |
| 파일 | `.fig`(Kiwi). 기준 레코드와 비교해 바뀐 필드를 병합한다 | `.fig`를 자체 Kiwi 모듈로 읽고, 편집하지 않은 레코드는 원본 바이트를 그대로 쓴다 |
| 배치 | Taffy(WebAssembly)와 자체 축 크기 계산 | 자체 구현(`engine/src/layout`). Figma 파일에 저장된 배치와 비교해 맞췄다 |
| 글자 | HarfBuzz와 CanvasKit 문단 | parley와 skrifa(Rust). 한글은 음절 단위로 줄을 바꾼다 |
| 편집 명령 | 편집기 모듈, 도구 등록부와 단축키 표 | `engine/src/api/catalog.rs`의 명령 목록이 도움말, MCP 스키마, 입력 검사를 겸한다 |
| 컴포넌트 | 인스턴스를 문서 노드로 펼쳐 저장하고 동기화한다 | 인스턴스 내부는 저장하지 않고 필요할 때 펼친다. 재정의만 저장한다 |
| 협업 | Yjs 문서, 필드 단위 병합, WebRTC와 클라우드 | 필드 단위 최종 쓰기 우선, 서버가 순서를 정한다. WebSocket과 WebRTC |
| AI | 앱 안의 대화 창(외부 모델 API)과 MCP. 핵심 도구 28개와 확장 도구 | MCP와 CLI. 핵심 도구 28개와 전체 명령. 모델 API를 직접 부르지 않는다 |
| 주요 외부 라이브러리 | CanvasKit, Taffy, HarfBuzz, Yjs, Vue, parse5, css-tree, Shiki, pptxgenjs, AI SDK | parley, skrifa, vello_cpu, i_overlay, kurbo, image, krilla, usvg, zip |

## 이식할 때 확인한 원본의 제한

- 인스턴스를 펼친 노드로 저장하므로 레이어 수가 늘수록 여는 시간과 메모리가 커진다. 레이어 100,000개 문서를 여는 데 4.4초가 걸린다(`PERFORMANCE.md`).
- 같은 경로의 재정의가 중복되거나 일부 필드가 바뀌면 항목별 병합 대신 필드를 통째로 교체한다. 모르는 필드가 모든 경우에 보존되지는 않는다.
- 점진 흐림, 유리, 노이즈, 텍스처는 Skia 셰이더로 구현되어 있다. Inkplane은 같은 속성을 읽어 CPU로 따로 계산하므로 픽셀 단위로 같지는 않다.

## 이전 Inkplane이 OpenPencil을 쓰던 곳

- `openpencil/`: Node 서버와 MCP 연결 코드가 `@open-pencil/core`를 import한다. 커밋된 적이 없는 실험이며, 2026-12-31에 저장소 밖으로 옮겼다.
- `src/bin/inkplane-op-check.rs`: 위 폴더의 JSON을 `include_str!`로 읽는 비교 시험 프로그램이다. 함께 옮겼다.
- 루트 `README.md`, `README.ko.md`: 위 폴더를 안내했다. 폴더를 옮기면서 새 편집기 안내로 바꿨다.
