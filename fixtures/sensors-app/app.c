/*
 * Virtual-sensor end-to-end check for pengudroid-shim's ASensorManager_* NDK
 * entry points. Links directly against libpengudroid_shim.so (DT_NEEDED, no
 * LD_PRELOAD), exactly like a native NDK/SDL game would.
 *
 * Exercises the documented NDK flow:
 *   getInstance -> getDefaultSensor/getSensorList -> createEventQueue ->
 *   enableSensor -> poll getEvents (reading ASensorEvent) -> destroyEventQueue.
 * Values come from the shared device profile (PENGUDROID_DEVICE_PROFILE),
 * so run-test.sh can prove live, externally-set readings arrive unchanged.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

/* ---- self-declared NDK ABI (opaque handles; layout is ours to define) ---- */
typedef void const* ASensor;
typedef ASensor const* const* ASensorList;
typedef void* ASensorManager;
typedef void* ASensorEventQueue;

typedef union {
    float v[16];
} sensor_un64; /* 64 bytes, matching the NDK union */

typedef struct ASensorEvent {
    int32_t version;   /* caller sets sizeof(ASensorEvent) */
    int32_t sensor;    /* offset  4 */
    int32_t type;      /* offset  8 */
    int32_t reserved0; /* offset 12 */
    int64_t timestamp; /* offset 16 */
    sensor_un64 un;    /* offset 24 */
    uint32_t flags;    /* offset 88 */
    int32_t reserved1[3];
} ASensorEvent;

#define ASENSOR_EVENT_SIZE ((int32_t)sizeof(ASensorEvent))
#define ASENSOR_TYPE_ACCELEROMETER 1
#define ASENSOR_TYPE_MAGNETIC_FIELD 2
#define ASENSOR_TYPE_GYROSCOPE 4
#define ASENSOR_TYPE_LIGHT 5

extern ASensorManager ASensorManager_getInstance(void);
extern ASensorManager ASensorManager_getInstanceForPackage(char const*);
extern int ASensorManager_getSensorList(ASensorManager*, ASensorList*);
extern ASensor ASensorManager_getDefaultSensor(ASensorManager*, int);
extern ASensor ASensorManager_getDefaultSensorEx(ASensorManager*, int, int);
extern ASensorEventQueue ASensorManager_createEventQueue(
    ASensorManager*, void*, int, void const*, void*);
extern int ASensorManager_destroyEventQueue(ASensorManager*, ASensorEventQueue*);
extern int ASensor_getType(ASensor const*);
extern char const* ASensor_getName(ASensor const*);
extern int ASensorEventQueue_enableSensor(ASensorEventQueue*, ASensor const*);
extern int ASensorEventQueue_disableSensor(ASensorEventQueue*, ASensor const*);
extern int ASensorEventQueue_setEventRate(ASensorEventQueue*, ASensor const*, int);
extern int ASensorEventQueue_hasEvents(ASensorEventQueue*);
extern ssize_t ASensorEventQueue_getEvents(ASensorEventQueue*, ASensorEvent*, size_t n);

static int fail(const char* why) {
    fprintf(stderr, "sensors: FAILED: %s\n", why);
    return 1;
}

int main(void) {
    ASensorManager mgr = ASensorManager_getInstance();
    if (mgr == NULL) return fail("getInstance returned NULL");
    printf("sensors: instance ok\n");

    ASensorList list = NULL;
    ssize_t n = ASensorManager_getSensorList(mgr, &list);
    if (n < 8 || list == NULL) {
        fprintf(stderr, "sensors: FAILED: list=%p n=%zd\n", (void*)list, n);
        return 1;
    }
    printf("sensors: list=%zd sensors\n", n);

    ASensor accel = ASensorManager_getDefaultSensor(mgr, ASENSOR_TYPE_ACCELEROMETER);
    ASensor gyro = ASensorManager_getDefaultSensor(mgr, ASENSOR_TYPE_GYROSCOPE);
    ASensor light = ASensorManager_getDefaultSensor(mgr, ASENSOR_TYPE_LIGHT);
    if (accel == NULL || gyro == NULL || light == NULL) {
        return fail("getDefaultSensor returned NULL for a supported type");
    }
    if (ASensor_getType(accel) != ASENSOR_TYPE_ACCELEROMETER ||
        ASensor_getType(gyro) != ASENSOR_TYPE_GYROSCOPE ||
        ASensor_getType(light) != ASENSOR_TYPE_LIGHT) {
        return fail("ASensor_getType mismatch");
    }
    printf("sensors: default accel=%p type=%d name=%s | gyro type=%d | light type=%d\n",
           (void*)accel, ASensor_getType(accel), ASensor_getName(accel),
           ASensor_getType(gyro), ASensor_getType(light));

    /* Every enumerated handle must be distinct and resolvable. */
    int registered = 0;
    for (ssize_t i = 0; i < n; i++) {
        ASensor s = list[i];
        int t = ASensor_getType(s);
        if (t == ASENSOR_TYPE_ACCELEROMETER) registered |= 1;
        if (t == ASENSOR_TYPE_GYROSCOPE) registered |= 2;
        if (t == ASENSOR_TYPE_LIGHT) registered |= 4;
        printf("sensors:   list[%zd] type=%d handle=%p\n", i, t, (void*)s);
    }
    if (registered != 7) return fail("enumeration missed a required sensor type");

    ASensorEventQueue q = ASensorManager_createEventQueue(mgr, NULL, 0, NULL, NULL);
    if (q == NULL) return fail("createEventQueue returned NULL");
    if (ASensorEventQueue_enableSensor(q, accel) != 0) return fail("enableSensor(accel)");
    if (ASensorEventQueue_enableSensor(q, gyro) != 0) return fail("enableSensor(gyro)");
    if (!ASensorEventQueue_hasEvents(q)) return fail("hasEvents false after enable");
    printf("sensors: queue enabled, hasEvents=1\n");

    ASensorEvent ev[8];
    int delivered = 0;
    for (int iter = 0; iter < 12 && delivered == 0; iter++) {
        memset(ev, 0, sizeof(ev));
        ev[0].version = ASENSOR_EVENT_SIZE; /* the NDK contract */
        ssize_t got = ASensorEventQueue_getEvents(q, ev, 8);
        for (ssize_t i = 0; i < got; i++) {
            printf("sensors: event type=%d ts=%lld x=%.4f y=%.4f z=%.4f\n",
                   ev[i].type, (long long)ev[i].timestamp,
                   (double)ev[i].un.v[0], (double)ev[i].un.v[1], (double)ev[i].un.v[2]);
            if (ev[i].type == ASENSOR_TYPE_ACCELEROMETER) delivered = 1;
        }
        usleep(20000);
    }
    if (!delivered) return fail("no accelerometer event delivered");

    if (ASensorManager_destroyEventQueue(mgr, q) != 0) return fail("destroyEventQueue");
    printf("sensors: RESULT OK (manager, list, defaults, queue, events)\n");
    return 0;
}
