public class Main {
    void m() {
        class Outer {
            String name() {
                return "outer";
            }

            class In {
                String owner() {
                    return name();
                }
            }
        }
        class P extends Outer {
            String name() {
                return "p";
            }

            class Q extends In {
            }
        }
        System.out.println(new P().new Q().owner());
    }

    public static void main(String[] args) {
        new Main().m();
    }
}
