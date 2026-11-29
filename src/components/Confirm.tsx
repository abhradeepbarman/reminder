import { createContext, useCallback, useContext, useState, type ReactNode } from "react";
import { Modal } from "./Modal";

interface Request {
  title: string;
  message: string;
  confirmLabel: string;
  resolve: (ok: boolean) => void;
}

type ConfirmFn = (title: string, message: string, confirmLabel?: string) => Promise<boolean>;

const ConfirmContext = createContext<ConfirmFn>(async () => false);

export function ConfirmProvider({ children }: { children: ReactNode }) {
  const [request, setRequest] = useState<Request | null>(null);

  const confirm = useCallback<ConfirmFn>(
    (title, message, confirmLabel = "Delete") =>
      new Promise((resolve) => setRequest({ title, message, confirmLabel, resolve })),
    [],
  );

  const close = (ok: boolean) => {
    request?.resolve(ok);
    setRequest(null);
  };

  return (
    <ConfirmContext.Provider value={confirm}>
      {children}
      {request && (
        <Modal
          title={request.title}
          onClose={() => close(false)}
          footer={
            <>
              <button className="btn btn-ghost" onClick={() => close(false)}>
                Cancel
              </button>
              <button className="btn btn-danger-solid" onClick={() => close(true)} autoFocus>
                {request.confirmLabel}
              </button>
            </>
          }
        >
          <p>{request.message}</p>
        </Modal>
      )}
    </ConfirmContext.Provider>
  );
}

export const useConfirm = () => useContext(ConfirmContext);
