import java.util.function.Supplier;

public class Main {
    private statusUpdater statusUpdater;

    static class Base {
        String who() {
            return "base";
        }
    }

    class statusUpdater extends Base {
        int count;

        @Override
        String who() {
            return "updater";
        }

        Runnable task() {
            return new Runnable() {
                public void run() {
                    synchronized (statusUpdater.this) {
                        statusUpdater.this.count++;
                    }
                }
            };
        }

        Supplier<String> parent() {
            return new Supplier<String>() {
                public String get() {
                    Supplier<String> ref = statusUpdater.super::who;
                    return statusUpdater.super.who() + "/" + ref.get() + "/" + statusUpdater.this.who();
                }
            };
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        m.statusUpdater = m.new statusUpdater();
        m.statusUpdater.task().run();
        System.out.println(m.statusUpdater.count);
        System.out.println(m.statusUpdater.parent().get());
    }
}
