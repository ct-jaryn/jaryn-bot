// Super AI Employee Bot 2.1 — UMDF2 + Virtual HID Framework (VHF) 复合虚拟键鼠驱动
// 特点：纯用户态运行（崩溃绝不蓝屏）、500ms Dead-Man's Switch 看门狗防卡键、句柄关闭自动全键抬起。

#include <windows.h>
#include <wdf.h>
#include <vhf.h>
#include "hid_descriptor.h"

#define BZVHID_WATCHDOG_MS 500

// {7E9B4C20-5A12-4F8B-9C41-3D2A8B6F0E11}
static const GUID GUID_DEVINTERFACE_BZVHID =
    { 0x7e9b4c20, 0x5a12, 0x4f8b, { 0x9c, 0x41, 0x3d, 0x2a, 0x8b, 0x6f, 0x0e, 0x11 } };

typedef struct _DEVICE_CONTEXT {
    VHFHANDLE vhf_handle;
    WDFTIMER  watchdog_timer;
    WDFWAITLOCK state_lock;
    ULONG     active_handles;
    UINT64    submitted_frames;
    ULONG     watchdog_resets;
    BOOLEAN   any_pressed;
    ULONGLONG last_activity_ms;
} DEVICE_CONTEXT, *PDEVICE_CONTEXT;

WDF_DECLARE_CONTEXT_TYPE_WITH_NAME(DEVICE_CONTEXT, BzVhidGetContext)

static NTSTATUS SubmitVhfBuffer(_In_ VHFHANDLE vhf, _In_reads_bytes_(len) UCHAR* buf, _In_ ULONG len) {
    HID_XFER_PACKET pkt;
    pkt.reportBuffer = buf;
    pkt.reportBufferLen = len;
    pkt.reportId = buf[0];
    return VhfReadReportSubmit(vhf, &pkt);
}

static VOID ReleaseAllLocked(_In_ PDEVICE_CONTEXT ctx) {
    if (!ctx->vhf_handle) return;
    BZVHID_REL_MOUSE_REPORT m = { BZVHID_REPORT_ID_REL_MOUSE, 0, 0, 0, 0, 0 };
    BZVHID_KEYBOARD_REPORT  k = { BZVHID_REPORT_ID_KEYBOARD, 0, 0, {0, 0, 0, 0, 0, 0} };
    (VOID)SubmitVhfBuffer(ctx->vhf_handle, (UCHAR*)&m, sizeof(m));
    (VOID)SubmitVhfBuffer(ctx->vhf_handle, (UCHAR*)&k, sizeof(k));
    ctx->any_pressed = FALSE;
}

static VOID BzVhidWatchdogTimerFunc(_In_ WDFTIMER timer) {
    WDFDEVICE dev = (WDFDEVICE)WdfTimerGetParentObject(timer);
    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    WdfWaitLockAcquire(ctx->state_lock, NULL);
    if (ctx->any_pressed && (GetTickCount64() - ctx->last_activity_ms) >= BZVHID_WATCHDOG_MS) {
        ReleaseAllLocked(ctx);
        ctx->watchdog_resets++;
    }
    WdfWaitLockRelease(ctx->state_lock);
}

static VOID BzVhidEvtFileCreate(_In_ WDFDEVICE dev, _In_ WDFREQUEST req, _In_ WDFFILEOBJECT file) {
    UNREFERENCED_PARAMETER(file);
    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    WdfWaitLockAcquire(ctx->state_lock, NULL);
    if (ctx->active_handles >= 1) {
        WdfWaitLockRelease(ctx->state_lock);
        WdfRequestComplete(req, STATUS_ACCESS_DENIED); // 单主控独占保护
        return;
    }
    ctx->active_handles++;
    ctx->last_activity_ms = GetTickCount64();
    WdfWaitLockRelease(ctx->state_lock);
    WdfRequestComplete(req, STATUS_SUCCESS);
}

static VOID BzVhidEvtFileClose(_In_ WDFFILEOBJECT file) {
    WDFDEVICE dev = WdfFileObjectGetDevice(file);
    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    WdfWaitLockAcquire(ctx->state_lock, NULL);
    if (ctx->active_handles > 0) ctx->active_handles--;
    ReleaseAllLocked(ctx); // 客户端退出或强杀时无条件全键抬起防卡键
    WdfWaitLockRelease(ctx->state_lock);
}

static VOID BzVhidEvtIoDeviceControl(
    _In_ WDFQUEUE queue,
    _In_ WDFREQUEST req,
    _In_ size_t out_len,
    _In_ size_t in_len,
    _In_ ULONG code
) {
    WDFDEVICE dev = WdfIoQueueGetDevice(queue);
    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    NTSTATUS st = STATUS_INVALID_DEVICE_REQUEST;
    size_t info = 0;

    if (code == IOCTL_BZVHID_SUBMIT_REPORT) {
        PVOID in_buf = NULL;
        st = WdfRequestRetrieveInputBuffer(req, 1, &in_buf, &in_len);
        if (NT_SUCCESS(st)) {
            UCHAR* raw = (UCHAR*)in_buf;
            BOOLEAN valid =
                (raw[0] == BZVHID_REPORT_ID_REL_MOUSE && in_len == sizeof(BZVHID_REL_MOUSE_REPORT)) ||
                (raw[0] == BZVHID_REPORT_ID_ABS_MOUSE && in_len == sizeof(BZVHID_ABS_MOUSE_REPORT)) ||
                (raw[0] == BZVHID_REPORT_ID_KEYBOARD  && in_len == sizeof(BZVHID_KEYBOARD_REPORT));
            if (!valid) {
                st = STATUS_INVALID_PARAMETER;
            } else {
                WdfWaitLockAcquire(ctx->state_lock, NULL);
                st = SubmitVhfBuffer(ctx->vhf_handle, raw, (ULONG)in_len);
                if (NT_SUCCESS(st)) {
                    ctx->submitted_frames++;
                    ctx->last_activity_ms = GetTickCount64();
                    ctx->any_pressed = (raw[0] == BZVHID_REPORT_ID_KEYBOARD)
                        ? (raw[1] != 0 || raw[3] != 0)
                        : (raw[1] != 0);
                }
                WdfWaitLockRelease(ctx->state_lock);
            }
        }
    } else if (code == IOCTL_BZVHID_RELEASE_ALL) {
        WdfWaitLockAcquire(ctx->state_lock, NULL);
        ReleaseAllLocked(ctx);
        WdfWaitLockRelease(ctx->state_lock);
        st = STATUS_SUCCESS;
    } else if (code == IOCTL_BZVHID_HEARTBEAT) {
        WdfWaitLockAcquire(ctx->state_lock, NULL);
        ctx->last_activity_ms = GetTickCount64();
        WdfWaitLockRelease(ctx->state_lock);
        st = STATUS_SUCCESS;
    } else if (code == IOCTL_BZVHID_GET_STATUS) {
        PVOID out_buf = NULL;
        st = WdfRequestRetrieveOutputBuffer(req, sizeof(BZVHID_DRIVER_STATUS), &out_buf, &out_len);
        if (NT_SUCCESS(st)) {
            BZVHID_DRIVER_STATUS* dst = (BZVHID_DRIVER_STATUS*)out_buf;
            WdfWaitLockAcquire(ctx->state_lock, NULL);
            dst->version_major = 2;
            dst->version_minor = 1;
            dst->active_handles = ctx->active_handles;
            dst->submitted_frames = ctx->submitted_frames;
            dst->watchdog_resets = ctx->watchdog_resets;
            dst->reserved = 0;
            WdfWaitLockRelease(ctx->state_lock);
            info = sizeof(BZVHID_DRIVER_STATUS);
        }
    }
    WdfRequestCompleteWithInformation(req, st, info);
}

static NTSTATUS BzVhidEvtDevicePrepareHardware(_In_ WDFDEVICE dev, _In_ WDFCMRESLIST raw, _In_ WDFCMRESLIST trans) {
    UNREFERENCED_PARAMETER(raw);
    UNREFERENCED_PARAMETER(trans);
    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    VHF_CONFIG vcfg;
    VHF_CONFIG_INIT(&vcfg, WdfDeviceWdmGetDeviceObject(dev), sizeof(BZVHID_REPORT_DESCRIPTOR), (PUCHAR)BZVHID_REPORT_DESCRIPTOR);
    vcfg.VendorID = 0x1209;  // pid.codes 开源测试 VID
    vcfg.ProductID = 0xB201; // Bot 2.1 Virtual HID
    vcfg.VersionNumber = 0x0210;
    NTSTATUS st = VhfCreate(&vcfg, &ctx->vhf_handle);
    if (!NT_SUCCESS(st)) return st;
    st = VhfStart(ctx->vhf_handle);
    if (NT_SUCCESS(st)) WdfTimerStart(ctx->watchdog_timer, WDF_REL_TIMEOUT_IN_MS(100));
    return st;
}

static NTSTATUS BzVhidEvtDeviceReleaseHardware(_In_ WDFDEVICE dev, _In_ WDFCMRESLIST trans) {
    UNREFERENCED_PARAMETER(trans);
    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    WdfTimerStop(ctx->watchdog_timer, TRUE);
    if (ctx->vhf_handle) {
        VhfDelete(ctx->vhf_handle, TRUE);
        ctx->vhf_handle = NULL;
    }
    return STATUS_SUCCESS;
}

static NTSTATUS BzVhidEvtDeviceAdd(_In_ WDFDRIVER drv, _Inout_ PWDFDEVICE_INIT init) {
    UNREFERENCED_PARAMETER(drv);
    WDF_PNPPNP_POWER_CALLBACKS pnp;
    WDF_PNPPNP_POWER_CALLBACKS_INIT(&pnp);
    pnp.EvtDevicePrepareHardware = BzVhidEvtDevicePrepareHardware;
    pnp.EvtDeviceReleaseHardware = BzVhidEvtDeviceReleaseHardware;
    WdfDeviceInitSetPnpPowerEventCallbacks(init, &pnp);

    WDF_FILEOBJECT_CONFIG fcfg;
    WDF_FILEOBJECT_CONFIG_INIT(&fcfg, BzVhidEvtFileCreate, BzVhidEvtFileClose, WDF_NO_EVENT_CALLBACK);
    WdfDeviceInitSetFileObjectConfig(init, &fcfg, WDF_NO_OBJECT_ATTRIBUTES);

    WDF_OBJECT_ATTRIBUTES attrs;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attrs, DEVICE_CONTEXT);
    WDFDEVICE dev = NULL;
    NTSTATUS st = WdfDeviceCreate(&init, &attrs, &dev);
    if (!NT_SUCCESS(st)) return st;

    PDEVICE_CONTEXT ctx = BzVhidGetContext(dev);
    RtlZeroMemory(ctx, sizeof(*ctx));
    st = WdfWaitLockCreate(WDF_NO_OBJECT_ATTRIBUTES, &ctx->state_lock);
    if (!NT_SUCCESS(st)) return st;

    WDF_TIMER_CONFIG tcfg;
    WDF_TIMER_CONFIG_INIT_PERIODIC(&tcfg, BzVhidWatchdogTimerFunc, 100);
    WDF_OBJECT_ATTRIBUTES tattrs;
    WDF_OBJECT_ATTRIBUTES_INIT(&tattrs);
    tattrs.ParentObject = dev;
    st = WdfTimerCreate(&tcfg, &tattrs, &ctx->watchdog_timer);
    if (!NT_SUCCESS(st)) return st;

    DECLARE_CONST_UNICODE_STRING(sym_name, BZVHID_DOS_DEVICE_NAME);
    (VOID)WdfDeviceCreateSymbolicLink(dev, &sym_name);
    (VOID)WdfDeviceCreateDeviceInterface(dev, &GUID_DEVINTERFACE_BZVHID, NULL);

    WDF_IO_QUEUE_CONFIG qcfg;
    WDF_IO_QUEUE_CONFIG_INIT_DEFAULT_QUEUE(&qcfg, WdfIoQueueDispatchSequential);
    qcfg.EvtIoDeviceControl = BzVhidEvtIoDeviceControl;
    return WdfIoQueueCreate(dev, &qcfg, WDF_NO_OBJECT_ATTRIBUTES, WDF_NO_HANDLE);
}

NTSTATUS DriverEntry(_In_ PDRIVER_OBJECT drv_obj, _In_ PUNICODE_STRING reg_path) {
    WDF_DRIVER_CONFIG cfg;
    WDF_DRIVER_CONFIG_INIT(&cfg, BzVhidEvtDeviceAdd);
    return WdfDriverCreate(drv_obj, reg_path, WDF_NO_OBJECT_ATTRIBUTES, &cfg, WDF_NO_HANDLE);
}
