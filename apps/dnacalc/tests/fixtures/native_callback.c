#include <stdint.h>

typedef int32_t (*Compare)(int32_t left, int32_t right);

/* An insertion sort that asks the caller for the order. */
int32_t SortItems(int32_t *items, int32_t count, Compare compare) {
    int32_t asked = 0;
    for (int32_t end = 1; end < count; ++end) {
        for (int32_t at = end; at > 0; --at) {
            ++asked;
            if (compare(items[at - 1], items[at]) <= 0) {
                break;
            }
            int32_t other = items[at];
            items[at] = items[at - 1];
            items[at - 1] = other;
        }
    }
    return asked;
}
