package pool.superstatic;

public class Sub extends Base {
    class Inner {
        int readStatic() {
            return Sub.super.no;
        }

        int readInstance() {
            return Sub.super.nf;
        }

        int thisStatic() {
            return Sub.this.no;
        }

        String append(int n) {
            Sub.super.open += n;
            return Sub.super.open;
        }
    }

    public static void main(String[] args) {
        Sub sub = new Sub();
        Inner inner = sub.new Inner();
        System.out.println(inner.readStatic() + " " + inner.readInstance() + " " + inner.append(7));
    }
}
