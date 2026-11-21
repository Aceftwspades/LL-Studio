/* Transcribed from Sebastiano Vigna's public-domain reference implementations:
   https://prng.di.unimi.it/splitmix64.c and https://prng.di.unimi.it/xoshiro256starstar.c */
#include <stdint.h>
#include <stdio.h>

static uint64_t x; /* splitmix64 state */
uint64_t sm_next(void) {
	uint64_t z = (x += 0x9e3779b97f4a7c15);
	z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9;
	z = (z ^ (z >> 27)) * 0x94d049bb133111eb;
	return z ^ (z >> 31);
}

static inline uint64_t rotl(const uint64_t x, int k) { return (x << k) | (x >> (64 - k)); }
static uint64_t s[4];
uint64_t xo_next(void) {
	const uint64_t result = rotl(s[1] * 5, 7) * 9;
	const uint64_t t = s[1] << 17;
	s[2] ^= s[0];
	s[3] ^= s[1];
	s[1] ^= s[2];
	s[0] ^= s[3];
	s[2] ^= t;
	s[3] = rotl(s[3], 45);
	return result;
}

int main(void) {
	uint64_t seeds[2] = {0, 0x0123456789ABCDEFULL};
	for (int k = 0; k < 2; k++) {
		x = seeds[k];
		printf("splitmix64 seed=%016llx:", (unsigned long long)seeds[k]);
		for (int i = 0; i < 8; i++) printf(" 0x%016llx", (unsigned long long)sm_next());
		printf("\n");
		x = seeds[k];
		for (int i = 0; i < 4; i++) s[i] = sm_next();
		printf("xoshiro256** seed=%016llx:", (unsigned long long)seeds[k]);
		for (int i = 0; i < 8; i++) printf(" 0x%016llx", (unsigned long long)xo_next());
		printf("\n");
	}
	return 0;
}
