public class A {
    static Handler<String> anonymous() {
        return new StrHandler() {
            public void handle(String s) {
                System.out.println("anonymous " + s);
            }
        };
    }

    static Handler<String> local() {
        class Local extends StrHandler {
            public void handle(String s) {
                System.out.println("local " + s);
            }
        }
        return new Local();
    }

    public static void main(String[] args) {
        anonymous().handle("x");
        local().handle("y");
    }
}
