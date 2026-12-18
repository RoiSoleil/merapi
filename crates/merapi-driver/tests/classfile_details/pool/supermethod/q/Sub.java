package pool.supermethod.q;

public class Sub extends pool.supermethod.p.Mid {
    final int f = 5;

    private int priv() {
        return 7;
    }

    class Inner {
        int a() {
            return Sub.super.sm(1);
        }

        int b() {
            return Sub.super.pub(2);
        }

        int c() {
            return Sub.super.sm(Sub.this.priv());
        }

        int d() {
            return Sub.super.smi(Sub.this.f);
        }

        int e() {
            return Sub.super.sm((int) Sub.super.pl);
        }

        String g() {
            Sub.super.sink(3);
            return Sub.super.tag("x", 4);
        }

        String h() {
            return Sub.super.<@pool.supermethod.p.A String>id("x");
        }
    }

    int direct() {
        return Sub.super.pub(1);
    }

    public static void main(String[] args) {
        Sub s = new Sub();
        Inner in = s.new Inner();
        System.out.println(s.direct() + " " + in.a() + " " + in.b() + " " + in.c() + " " + in.d() + " "
                + in.e() + " " + in.h());
        System.out.println(in.g());
    }
}
