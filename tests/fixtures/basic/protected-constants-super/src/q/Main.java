package q;

import java.util.function.Supplier;

public class Main extends p.Base {
    protected int count = 100;

    class Inner {
        String run() {
            return K + NAME + tag + Main.K + count;
        }
    }

    String sup() {
        Supplier<String> s = () -> super.count + " " + super.hello() + " " + count;
        return super.count + " " + this.count + " " + s.get();
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.new Inner().run());
        System.out.println(m.sup());
    }
}
