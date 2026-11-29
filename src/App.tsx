import { ConfirmProvider } from "./components/Confirm";
import { Dashboard } from "./components/Dashboard";
import { ToastProvider } from "./components/Toasts";

function App() {
  return (
    <ToastProvider>
      <ConfirmProvider>
        <Dashboard />
      </ConfirmProvider>
    </ToastProvider>
  );
}

export default App;
