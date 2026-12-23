package q;

public class Main extends p.Base implements p.Constants {
    class Inner {
        String read() {
            return count + " " + size + " " + boxed + " " + (name += "!") + Main.this.count;
        }
    }

    public static void main(String[] args) {
        switch (10) {
            case count:
                System.out.println("constant");
        }
        System.out.println(new Main().new Inner().read());
    }
}
