package p;

public class Main {
    interface Factory {
        String LOG = "factory";
        String PKG = "factory-pkg";

        interface Life extends Factory {
        }
    }

    static class Life extends q.Base implements Factory.Life {
        String log() {
            return LOG + " " + PKG + " " + Life.LOG + " " + this.PKG;
        }
    }

    static class Own {
        private static final String LOG = "own";

        static class Sub extends Own implements Factory {
            String log() {
                return LOG + " " + Sub.LOG;
            }
        }
    }

    public static void main(String[] args) {
        System.out.println(new Life().log());
        System.out.println(new Own.Sub().log());
        System.out.println(q.Base.peek());
    }
}
