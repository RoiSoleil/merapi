package pool.supermethod.p;

public class Same extends Base {
    class Inner {
        int a() {
            return Same.super.sm(1);
        }

        int b() {
            return Same.super.pkg(2);
        }

        int c() {
            return Same.super.pub(3);
        }
    }

    public static void main(String[] args) {
        Inner in = new Same().new Inner();
        System.out.println(in.a() + " " + in.b() + " " + in.c());
    }
}
