# docker 모듈

`src-tauri/src/docker/`는 엔진이 연 중계 포트(`127.0.0.1:<port>`)로 Docker API를 호출한다. UI(Tauri 명령)는 이 모듈만 쓴다.

| 파일 | 역할 |
|---|---|
| `model.rs` | 시안(`docs/Gorae-design-handoff`)이 쓰는 표시 모델과 순수 변환 함수: 상태 문구(`실행 중 · 2시간`, `종료됨 (0)`, `오류 종료 (137)`), 포트 표기(`8080→80`), 상대 시간(`2시간 전`, `어제`, `2주 전`), 크기, 환경 변수 비밀 판별, 로그 수준, CPU %·메모리 계산 |
| `client.rs` | `DockerApi`(bollard): 버전, 컨테이너·이미지 목록, 상세(inspect), 시작·중지·재시작, 로그·사용량·이벤트 스트림 |
| `watch.rs` | `ChangeFeed`: 엔진이 실행 중일 때만 `/events`를 구독하고 변경이 있으면 숫자(revision)를 올린다. UI는 숫자가 바뀔 때 목록을 다시 읽는다 |

## 결정
- **오류 메시지**: 엔진이 돌려준 문구를 그대로 쓴다(`No such container`, `port is already allocated` 등). 조작 실패 때 UI가 그대로 보여 준다.
- **이벤트**: 이벤트 내용은 쓰지 않고 "바뀌었다"는 신호로만 쓴다. 150 ms 안에 이어지는 이벤트는 한 번으로 합친다. 연결이 끊기면 1초부터 10초까지 백오프하며 다시 연결하고, 다시 연결할 때도 한 번 알려 놓친 변경을 따라잡는다. 이벤트가 없으면 아무것도 깨어나지 않는다(폴링 없음). 엔진이 멈추면 구독도 멈춘다.
- **실행 시간**: 목록은 `Up 2 hours` 같은 상태 문자열을, 상세는 `StartedAt`을 읽어 한국어(`2시간`)로 바꾼다.
- **이미지 "사용 중"**: 중지된 컨테이너를 포함해 컨테이너가 쓰는 이미지. 사용량 합계는 이미지 크기의 합이라 레이어를 공유하는 이미지는 실제보다 크게 나온다(`docker system df`의 고유 크기와 다를 수 있다).
- **정렬**: 컨테이너는 실행 중인 것 먼저, 그 안에서 이름순. 이미지는 저장소·태그순.
- **bollard 열거형**: 변형 이름에 의존하지 않도록 serde로 문자열로 바꿔 쓴다(버전이 바뀌어도 깨지지 않게).
- 컨테이너 생성·삭제는 만들지 않았다(시안에 화면이 없음).

## 시험
- 단위 테스트(`cargo test --lib`): 표시 모델 전체. 시안의 문구 규칙과 같은 입력/출력을 확인한다.
- 종단 간(`cargo test --test docker_e2e -- --ignored --test-threads=1`, 엔진이 꺼져 있어야 함, 시험용 컨테이너 `gorae-e2e-*`는 끝나면 지움):
  - 목록(실행/종료 코드 3, 포트 게시), 이미지(사용 중), 상세(명령, 재시작 정책, 포트, 환경 변수 비밀 값), 로그(stdout/stderr, 수준), 사용량 2회,
    중지·시작·재시작과 그때마다 변경 알림, 없는 컨테이너 오류 메시지, 정리 뒤 목록 갱신.
  - 엔진 재시작 뒤 구독이 다시 붙어 알림이 오는지, 엔진이 꺼진 동안은 알림이 없는지.

## 볼륨
`list_volumes`(컨테이너 마운트 이름으로 사용처 계산), `remove_volume`, `prune_anonymous_volumes`(Docker 29.x의 `/volumes/prune`은 기본이 익명 볼륨만). 이벤트 피드에 `volume` 종류를 추가했다. e2e `volumes_list_remove_and_prune`.

## 삭제·pull·프로젝트 동작 (0.2.0)
`client.rs`에 `remove_container`, `remove_image`, `prune_dangling_images`, `pull_image`(콜백으로 층별 진행), `project_action`(compose 라벨 기준 일괄 동작)을 추가했다. 오류 문구 변환은 `docker/pull.rs`. 실제 엔진 e2e(`removal_pull_projects_and_run_command`)로 확인했다.
