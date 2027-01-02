# 제3자 저작물

배포물에 들어가는 저작물의 라이선스 전문은 `engine/THIRD-PARTY.txt`에 있다. `node engine/notices.mjs`가 Cargo 패키지, 글꼴, 아이콘의 라이선스 파일을 모아 만든다. `window.sh`는 이 파일이 최신이 아니면 실패한다. 편집기의 도구 메뉴 "오픈소스 고지"와 `inkplane licenses` 명령으로도 볼 수 있다.

## OpenPencil

OpenPencil 0.19.0의 저작권자는 "2026 Danila Poyarkov and OpenPencil contributors"다. 가져온 것은 다음 두 가지이고 모두 MIT 범위의 파일에서 왔다.

| Inkplane 파일 | 가져온 내용 | 원본 | 라이선스 |
|---|---|---|---|
| `engine/assets/template.fig-kiwi` | 새 `.fig`를 만들 때 쓰는 Figma Kiwi 스키마와 머리말 | `packages/kiwi`, `packages/fig` | MIT |
| `engine/src/geometry/stroke.rs` | 화살표 머리의 치수 | `packages/scene-graph/src/arrow-caps` | MIT |

나머지 Rust 코드는 새로 작성했다. 속성의 뜻, 재정의 경로 규칙, 파일 구조를 확인할 때 OpenPencil의 소스와 시험을 참고했다. Apache-2.0 범위(`packages/cloud`의 서버와 관련 화면)의 코드는 가져오지 않았다.

## 형식을 참고한 저작물

| Inkplane 파일 | 내용 | 원본 | 라이선스 |
|---|---|---|---|
| `engine/src/kiwi/` | 읽기·쓰기 함수의 형태 | grafta-kiwi 0.7.1 | `engine/THIRD-PARTY.txt`에 전문 |

## 글꼴과 아이콘

| 파일 | 저작물 | 라이선스 | 바꾼 점 |
|---|---|---|---|
| `engine/assets/fonts/Inter.ttf` | Inter 3.19 | OFL 1.1 | 없음 |
| `engine/assets/fonts/NotoSansKR.ttf` | Noto Sans KR | OFL 1.1 | 없음 |
| `engine/assets/fonts/PretendardVariable.ttf` | Pretendard | OFL 1.1 | 없음 |
| `engine/assets/fonts/NotoSansSC-spare.ttf` | Noto Sans SC | OFL 1.1 | Noto Sans KR에 없는 한자 8,707자만 남기고 이름을 "Noto Sans SC Spare"로 바꿨다 |
| `engine/assets/fonts/JetBrainsMono.ttf` | JetBrains Mono | OFL 1.1 | 없음 |
| `engine/assets/fonts/NotoColorEmoji.ttf` | Noto Color Emoji | OFL 1.1 | SVG 표를 뺐다 |
| `web/app`의 아이콘 | Lucide | ISC | 쓰는 아이콘만 넣었다 |

글꼴 두 개는 `engine/spare_fonts.py`로 줄였다. OFL은 소프트웨어에 포함해 배포하는 것을 허용한다. 각 글꼴의 라이선스 전문은 같은 폴더의 `*-OFL.txt`에 있다.

## macOS 앱의 업데이트

`desktop/sparkle.sh`가 Sparkle 2.11.2의 배포 파일을 SHA-256으로 확인해 받고, 앱에 `Sparkle.framework`로 넣는다. 샌드박스용 부속 프로그램과 헤더는 뺐다. 라이선스는 MIT이고, 포함된 다른 저작물의 고지까지 담은 전문이 앱 안의 `Contents/Resources/Sparkle.txt`에 있다.

## 배포하지 않는 저작물

개발과 비교에만 쓰는 `tiny-skia`(dev-dependency)와 OpenPencil 자체는 배포물에 들어가지 않는다.
