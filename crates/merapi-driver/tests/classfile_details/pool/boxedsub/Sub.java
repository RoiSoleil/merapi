package pool.boxedsub;

public class Sub extends pool.boxedbase.Base {
    static int bump() {
        System.out.print("B");
        return 2;
    }

    class Inner {
        String a() {
            Sub.super.pbi = null;
            System.out.print("A");
            try {
                Sub.super.pbi += bump();
            } catch (NullPointerException e) {
                System.out.print("N");
            }
            return String.valueOf(Sub.super.pbi);
        }

        String b() {
            Sub.super.ubi = null;
            System.out.print("C");
            try {
                Sub.super.ubi += bump();
            } catch (NullPointerException e) {
                System.out.print("M");
            }
            return String.valueOf(Sub.super.ubi);
        }

        Integer c() {
            Sub.super.pbi = 1;
            return Sub.super.pbi += bump();
        }

        Integer d() {
            Sub.super.pbi = 1;
            return ++Sub.super.pbi;
        }

        Integer e() {
            Sub.super.pbi = 1;
            return Sub.super.pbi++;
        }

        Integer f() {
            Sub.super.pbi = 2;
            return Sub.super.pbi--;
        }

        Long g() {
            Sub.super.pl = 2L;
            return Sub.super.pl += bump();
        }

        int h() {
            Sub.super.ubi = 5;
            Sub.super.ubi += 3;
            return Sub.super.ubi;
        }
    }

    public static void main(String[] args) {
        Inner x = new Sub().new Inner();
        System.out.println(x.a());
        System.out.println(x.b());
        System.out.println(x.c());
        System.out.println(x.d());
        System.out.println(x.e());
        System.out.println(x.f());
        System.out.println(x.g());
        System.out.println(x.h());
    }
}
