package pool.qualsub;

public class Sub extends pool.qualbase.Base {
    class Inner {
        void a() {
            Sub.super.ni = 2;
        }

        int b() {
            return Sub.super.ni++;
        }

        void f() {
            Sub.super.st = "x";
        }

        String g() {
            return Sub.super.st += "y";
        }

        int h() {
            return Sub.super.ni += 3;
        }

        int i() {
            return ++Sub.super.ni;
        }

        int j() {
            return Sub.super.ni--;
        }

        int k() {
            return --Sub.super.ni;
        }

        int l() {
            return Sub.super.ni <<= 2;
        }

        boolean m() {
            Sub.super.bo = true;
            return Sub.super.bo;
        }

        String p(byte b, short s) {
            Sub.super.st += b;
            return Sub.super.st += s;
        }

        String r(byte b, short s) {
            Sub.this.ps += b;
            return Sub.this.ps += s;
        }

        int pub() {
            Sub.super.pub = 2;
            Sub.super.pub += 3;
            return Sub.super.pub++;
        }
    }

    public static void main(String[] args) {
        Sub sub = new Sub();
        Inner x = sub.new Inner();
        x.a();
        System.out.println(x.b() + " " + pool.qualbase.Base.st + " " + x.g() + " " + x.h());
        System.out.println(x.i() + " " + x.j() + " " + x.k() + " " + x.l());
        System.out.println(x.m() + " " + x.p((byte) 4, (short) 5) + " " + x.r((byte) 6, (short) 7) + " " + x.pub());
    }
}
