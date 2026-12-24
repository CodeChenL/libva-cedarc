CC = aarch64-linux-gnu-gcc
SDK_INC = /usr/include
SDK_LIB = /usr/lib/aarch64-linux-gnu
CFLAGS = -std=gnu11 -O2 -g -Wall -Wextra -Werror

replay: replay.c Makefile
	$(CC) -isystem "$(SDK_INC)" $(CFLAGS) -fplt $< $(LDFLAGS) \
	    -L"$(SDK_LIB)" -Wl,-rpath-link,"$(SDK_LIB)" -lvdecoder -lMemAdapter -ldl -o $@
