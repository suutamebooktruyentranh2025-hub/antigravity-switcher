export interface ConfirmDialogProps {
  title: string;
  body: string;
  confirm_label: string;
  cancel_label: string;
  confirm_tone?: "danger" | "primary";
  on_confirm: () => void;
  on_cancel: () => void;
}

export function ConfirmDialog({
  title,
  body,
  confirm_label,
  cancel_label,
  confirm_tone = "primary",
  on_confirm,
  on_cancel,
}: ConfirmDialogProps) {
  return (
    <div
      className="dialog-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          on_cancel();
        }
      }}
    >
      <div className="dialog" role="dialog" aria-modal="true" aria-label={title}>
        <h2>{title}</h2>
        <p className="muted">{body}</p>
        <div className="dialog-actions">
          <button type="button" className="action-button" onClick={on_cancel}>
            {cancel_label}
          </button>
          <button
            type="button"
            className={`action-button ${confirm_tone}`}
            onClick={on_confirm}
          >
            {confirm_label}
          </button>
        </div>
      </div>
    </div>
  );
}
