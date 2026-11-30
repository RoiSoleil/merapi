package p;

public class Outer {
    private final String parent = "outer-parent";
    private final String name = "outer-name";

    class Dialog extends java.awt.Component {
        String display() {
            Runnable r = new Runnable() {
                @Override
                public void run() {
                    System.out.println(parent + " " + name);
                }
            };
            r.run();
            return parent;
        }
    }

    public static void main(String[] args) {
        System.out.println(new Outer().new Dialog().display());
    }
}
