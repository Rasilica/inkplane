#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

typedef struct InkTarget InkTarget;
InkTarget *ink_select(const char *path);
void ink_release(InkTarget *ticket);
bool ink_info(const InkTarget *ticket, uint64_t *size, int64_t *millis);
bool ink_same(const InkTarget *a, const InkTarget *b);
bool ink_begin(InkTarget *ticket, uint64_t length);
bool ink_push(InkTarget *ticket, const uint8_t *bytes, size_t count);
bool ink_finish(InkTarget *ticket);
void ink_abort(InkTarget *ticket);

// Claude Code and Codex. A char * that is given back belongs to the caller, who ends it with ink_free.
typedef struct InkWork InkWork;
void ink_free(char *text);
char *ink_helpers(void);
char *ink_helper_place(const char *kind);
InkWork *ink_ask(const char *kind, const char *model, const char *system, const char *input,
                 const char *folder, const char *relay);
char *ink_next(const InkWork *work);
bool ink_tell(const InkWork *work, size_t caller, const char *line);
void ink_stop(const InkWork *work);
void ink_dismiss(InkWork *work);
bool ink_relay(const char *socket);
