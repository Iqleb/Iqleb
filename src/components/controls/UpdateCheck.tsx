import { useEffect, useId, useRef, useState } from "react";
import { createPortal, flushSync } from "react-dom";
import { useT } from "../../hooks/useI18n";
import { usePressBeside } from "../../hooks/usePressBeside";

type Props = { url: string; onConfirm: () => Promise<unknown> };
type TriggerProps = Props & { label?: string; className?: string };

export function UpdateCheck({ label, className = "small", ...props }: TriggerProps) {
  const t = useT();
  const trigger = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const close = () => {
    flushSync(() => setOpen(false));
    trigger.current?.focus();
  };
  return (
    <>
      <button ref={trigger} type="button" className={className} aria-haspopup="dialog" onClick={() => setOpen(true)}>
        {label ?? t("updateCheck")}
      </button>
      {open && createPortal(<UpdateDialog {...props} onClose={close} />, document.body)}
    </>
  );
}

function UpdateDialog({ url, onConfirm, onClose }: Props & { onClose: () => void }) {
  const t = useT();
  const id = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const opening = useRef(false);
  const [failed, setFailed] = useState(false);
  const beside = usePressBeside(onClose);

  useEffect(() => {
    if (dialog.current && !dialog.current.open) dialog.current.showModal();
    cancel.current?.focus();
  }, []);

  const confirm = () => {
    if (opening.current) return;
    opening.current = true;
    setFailed(false);
    onConfirm().then(onClose, () => {
      opening.current = false;
      setFailed(true);
    });
  };

  return (
    <dialog
      ref={dialog}
      className="updatecheck"
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-sends ${id}-url`}
      onClose={onClose}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }}
      {...beside}
    >
      <div className="updatecheck__body">
        <h2 id={`${id}-title`}>{t("updateCheck")}</h2>
        <p id={`${id}-sends`}>{t("updatePageSends")}</p>
        <p id={`${id}-url`} className="updatecheck__url" dir="ltr">
          <bdi>{url}</bdi>
        </p>
        {failed && (
          <p className="updatecheck__failed" role="alert">
            {t("updatePageFailed")}
          </p>
        )}
        <div className="updatecheck__actions">
          <button ref={cancel} type="button" onClick={onClose}>
            {t("cancel")}
          </button>
          <button type="button" className="primary" onClick={confirm}>
            {t("open")}
          </button>
        </div>
      </div>
    </dialog>
  );
}
