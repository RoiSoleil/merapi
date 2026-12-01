package app.ui;

public class Outer {
    String name = "outer";

    class Inner {
        String name = "inner";

        Runnable task() {
            String app = "variable";
            return new Runnable() {
                public void run() {
                    System.out.println(app.ui.Outer.this.name + " " + app.ui.Outer.Inner.this.name + " " + app.length());
                }
            };
        }
    }

    public static void main(String[] args) {
        new Outer().new Inner().task().run();
    }
}
