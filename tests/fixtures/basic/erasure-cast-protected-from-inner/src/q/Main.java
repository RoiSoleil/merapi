package q;

public class Main extends p.Base {
    class Inner {
        String get() {
            Node n = nodes().get(0);
            return n.name();
        }
    }

    String run() {
        Runnable r = new Runnable() {
            public void run() {
                Node n = nodes().get(0);
                System.out.println(n.name());
            }
        };
        r.run();
        class Local {
            String get() {
                Node n = nodes().get(0);
                return n.name();
            }
        }
        return new Inner().get() + new Local().get();
    }

    public static void main(String[] args) {
        System.out.println(new Main().run());
    }
}
