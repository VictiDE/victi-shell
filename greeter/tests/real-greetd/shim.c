/* Preloaded into greetd (and its session workers) by run.sh, inside an
 * unprivileged user namespace: the three calls greetd makes that such a
 * namespace refuses, made to succeed without doing anything.
 *
 * - initgroups/setgroups: an unprivileged user namespace has setgroups
 *   denied (/proc/self/setgroups), and greetd's worker panics when it cannot
 *   set the user's groups before setuid.
 * - mlockall: RLIMIT_MEMLOCK still applies; greetd locks all its pages.
 *
 * Nothing else of greetd is changed. The greeter and the session do not get
 * this library: greetd starts them with PAM's environment only. */
#include <grp.h>
#include <sys/types.h>

int initgroups(const char *user, gid_t group) {
    (void)user;
    (void)group;
    return 0;
}

int setgroups(size_t size, const gid_t *list) {
    (void)size;
    (void)list;
    return 0;
}

int mlockall(int flags) {
    (void)flags;
    return 0;
}
