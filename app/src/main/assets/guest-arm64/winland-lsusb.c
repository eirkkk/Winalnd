/*
 * Winland replacement for `lsusb` (installed as /usr/local/bin/lsusb).
 *
 * Android's app sandbox hides /dev/bus/usb and sysfs from the guest, and the
 * guest's libusb is built with libudev, so its normal enumeration returns an
 * empty list. Follow Termux:API's approach instead: list the devices that the
 * host WinlandService has permission for, obtain each usbfs fd over the same
 * SCM_RIGHTS broker used by libwinland-usb.so, and pass it straight into
 * libusb_wrap_sys_device(). No root, no udev database, no enumeration.
 *
 * Build inside the guest:
 *   gcc -O2 -o winland-lsusb winland-lsusb.c \
 *       /usr/lib/aarch64-linux-gnu/libusb-1.0.so.0
 */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <unistd.h>

#define BROKER_NAME "winland.server.usb"
#define DEV_LIST "/usr/local/lib/winland/usb-devices.txt"
#define USB_DEVPATH "/dev/bus/usb/"

/* libusb ABI declarations (the guest has no libusb-1.0 headers). */
typedef struct libusb_context libusb_context;
typedef struct libusb_device libusb_device;
typedef struct libusb_device_handle libusb_device_handle;
struct winland_usb_desc {
    uint8_t bLength, bDescriptorType, bcdUSB_lo, bcdUSB_hi;
    uint8_t bDeviceClass, bDeviceSubClass, bDeviceProtocol, bMaxPacketSize0;
    uint16_t idVendor, idProduct, bcdDevice;
    uint8_t iManufacturer, iProduct, iSerialNumber, bNumConfigurations;
};
extern int libusb_init(libusb_context **);
extern int libusb_wrap_sys_device(libusb_context *, intptr_t, libusb_device_handle **);
extern libusb_device *libusb_get_device(libusb_device_handle *);
extern int libusb_get_device_descriptor(libusb_device *, struct winland_usb_desc *);
extern int libusb_get_bus_number(libusb_device *);
extern int libusb_get_device_address(libusb_device *);
extern int libusb_get_string_descriptor_ascii(libusb_device_handle *, uint8_t,
                                              unsigned char *, int);
extern void libusb_close(libusb_device_handle *);
extern void libusb_exit(libusb_context *);

static int broker_fd(const char *path)
{
    struct sockaddr_un addr;
    char request[256];
    char status = 1;
    struct iovec iov;
    struct msghdr msg;
    union {
        char buf[CMSG_SPACE(sizeof(int))];
        struct cmsghdr align;
    } control;
    struct cmsghdr *cmsg;
    int received = -1;

    int sock = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (sock < 0)
        return -1;
    memset(&addr, 0, sizeof(addr));
    addr.sun_family = AF_UNIX;
    addr.sun_path[0] = '\0';
    strncpy(addr.sun_path + 1, BROKER_NAME, sizeof(addr.sun_path) - 2);
    socklen_t len = (socklen_t)(offsetof(struct sockaddr_un, sun_path) +
                                1 + strlen(BROKER_NAME));
    if (connect(sock, (struct sockaddr *)&addr, len) < 0) {
        close(sock);
        return -1;
    }
    int n = snprintf(request, sizeof(request), "%s\n", path);
    if (n <= 0 || n >= (int)sizeof(request) ||
        send(sock, request, (size_t)n, MSG_NOSIGNAL) != n) {
        close(sock);
        return -1;
    }
    memset(&msg, 0, sizeof(msg));
    memset(&control, 0, sizeof(control));
    iov.iov_base = &status;
    iov.iov_len = 1;
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.buf;
    msg.msg_controllen = sizeof(control.buf);
    n = recvmsg(sock, &msg, 0);
    close(sock);
    if (n != 1 || status != 0)
        return -1;
    for (cmsg = CMSG_FIRSTHDR(&msg); cmsg; cmsg = CMSG_NXTHDR(&msg, cmsg)) {
        if (cmsg->cmsg_level == SOL_SOCKET && cmsg->cmsg_type == SCM_RIGHTS &&
            cmsg->cmsg_len >= CMSG_LEN(sizeof(int))) {
            memcpy(&received, CMSG_DATA(cmsg), sizeof(int));
            break;
        }
    }
    return received;
}

static void describe(libusb_context *ctx, const char *bus, const char *dev)
{
    char path[64];
    snprintf(path, sizeof(path), USB_DEVPATH "%s/%s", bus, dev);
    int fd = broker_fd(path);
    if (fd < 0)
        return;

    libusb_device_handle *handle = NULL;
    int rc = libusb_wrap_sys_device(ctx, (intptr_t)fd, &handle);
    if (rc != 0 || !handle) {
        close(fd);
        return;
    }
    libusb_device *device = libusb_get_device(handle);
    struct winland_usb_desc desc;
    memset(&desc, 0, sizeof(desc));
    if (device && libusb_get_device_descriptor(device, &desc) == 0) {
        unsigned char buffer[256];
        char maker[128] = "", product[128] = "";
        if (desc.iManufacturer &&
            libusb_get_string_descriptor_ascii(handle, desc.iManufacturer,
                                               buffer, sizeof(buffer)) > 0) {
            snprintf(maker, sizeof(maker), " %s", (char *)buffer);
        }
        if (desc.iProduct &&
            libusb_get_string_descriptor_ascii(handle, desc.iProduct,
                                               buffer, sizeof(buffer)) > 0) {
            snprintf(product, sizeof(product), " %s", (char *)buffer);
        }
        printf("Bus %03d Device %03d: ID %04x:%04x%s%s\n",
               device ? libusb_get_bus_number(device) : atoi(bus),
               device ? libusb_get_device_address(device) : atoi(dev),
               desc.idVendor, desc.idProduct, maker, product);
    }
    libusb_close(handle);   /* libusb keeps the wrapped fd; close it ourselves. */
    close(fd);
}

int main(void)
{
    FILE *list = fopen(DEV_LIST, "r");
    if (!list) {
        fprintf(stderr, "winland-lsusb: no USB device list\n");
        return 1;
    }
    char line[128];
    char devices[256][2][16];
    int count = 0;
    while (count < 256 && fgets(line, sizeof(line), list)) {
        char bus[16], dev[16];
        if (sscanf(line, "%15[^/]/%15[^/\r\n]", bus, dev) != 2)
            continue;
        snprintf(devices[count][0], 16, "%s", bus);
        snprintf(devices[count][1], 16, "%s", dev);
        count++;
    }
    fclose(list);

    libusb_context *ctx = NULL;
    if (libusb_init(&ctx) != 0) {
        fprintf(stderr, "winland-lsusb: libusb_init failed\n");
        return 1;
    }
    for (int i = 0; i < count; i++)
        describe(ctx, devices[i][0], devices[i][1]);
    libusb_exit(ctx);
    return 0;
}
