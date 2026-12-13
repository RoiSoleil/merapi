public class Main {
    public static void main(String[] args) {
        Top<Runnable> support = new Top<Runnable>(Runnable.class) {
            private static final long serialVersionUID = 1L;

            @Override
            protected Object create() {
                return new Inner() {
                    @Override
                    public Object invoke(Object arg) {
                        return super.invoke(arg);
                    }
                };
            }
        };
        Object raw = new Top(Runnable.class) {
            @Override
            protected Object create() {
                return new Inner() {
                };
            }
        };
        Top<String> stat = new Top<String>(String.class) {
        };
        System.out.println(((Top.Inner) support.create()).invoke(null));
        System.out.println(raw.getClass().getSuperclass().getSimpleName());
        System.out.println(stat.getClass().getSuperclass().getSimpleName());
    }
}

class Top<L> {
    Top(Class<L> type) {
    }

    protected class Inner {
        public Object invoke(Object arg) {
            return "inner";
        }
    }

    protected Object create() {
        return new Inner();
    }
}
