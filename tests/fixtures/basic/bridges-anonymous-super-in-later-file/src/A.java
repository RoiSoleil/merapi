public class A {
    static Handler<String> anonymous() {
        return new StrHandler() {
            public void handle(String s) {
                System.out.println("anonymous " + s);
            }
        };
    }

    static Handler<String> inherited() {
        return new StrHandler() {
            public String toString() {
                return "inherited";
            }
        };
    }

    static Handler<String> local() {
        class Local extends StrHandler {
            int calls;
        }
        return new Local();
    }

    public static void main(String[] args) {
        anonymous().handle("x");
        inherited().handle("y");
        local().handle("z");
    }
}
