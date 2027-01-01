#define _GNU_SOURCE
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static volatile sig_atomic_t timed_out;
static pid_t child;

static void on_alarm(int signal_number) {
    (void)signal_number;
    timed_out = 1;
    kill(-child, SIGKILL);
}

static double seconds(struct timeval value) {
    return value.tv_sec + value.tv_usec / 1e6;
}

int main(int argc, char **argv) {
    if (argc < 5) {
        fprintf(stderr, "usage: measure <report> <timeout-seconds> <stdout> <program> [args...]\n");
        return 2;
    }
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    child = fork();
    if (child < 0) {
        perror("fork");
        return 2;
    }
    if (child == 0) {
        setpgid(0, 0);
        int input = open("/dev/null", O_RDONLY);
        int output = open(argv[3], O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (input < 0 || output < 0) {
            _exit(126);
        }
        dup2(input, 0);
        dup2(output, 1);
        execvp(argv[4], argv + 4);
        perror("execvp");
        _exit(127);
    }
    setpgid(child, child);
    signal(SIGALRM, on_alarm);
    alarm((unsigned)atoi(argv[2]));
    int status = 0;
    struct rusage usage;
    while (wait4(child, &status, 0, &usage) < 0) {
    }
    clock_gettime(CLOCK_MONOTONIC, &end);
    FILE *report = fopen(argv[1], "w");
    if (!report) {
        perror("report");
        return 2;
    }
    double wall = (end.tv_sec - start.tv_sec) + (end.tv_nsec - start.tv_nsec) / 1e9;
    int code = WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status);
    fprintf(report,
            "{\"wall_s\": %.6f, \"cpu_s\": %.6f, \"peak_rss_bytes\": %lld, \"exit\": %d, \"timed_out\": %s}\n",
            wall, seconds(usage.ru_utime) + seconds(usage.ru_stime),
            (long long)usage.ru_maxrss * 1024, code, timed_out ? "true" : "false");
    fclose(report);
    return 0;
}
