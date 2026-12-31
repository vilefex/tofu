#ifndef TOFU_H
#define TOFU_H

#include <stdbool.h>

bool tofu_init(const char *data_dir);
char *tofu_call(const char *request);
void tofu_free(char *response);

#endif
