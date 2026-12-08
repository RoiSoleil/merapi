import java.io.*;

class SV {
    static value class A implements Serializable {
        private static final long serialVersionUID = 1L;
        int x = 1;
        private void writeObject(ObjectOutputStream s) throws IOException {}
        private void readObject(ObjectInputStream s) throws IOException, ClassNotFoundException {}
        private void readObjectNoData() throws ObjectStreamException {}
    }
    static value class B implements Serializable {
        private static final long serialVersionUID = 1L;
        Object writeReplace() throws ObjectStreamException { return null; }
        void writeObject(ObjectOutputStream s) throws IOException {}
    }
    static abstract value class C implements Serializable {
        private static final long serialVersionUID = 1L;
    }
    static class D extends C {
        private static final long serialVersionUID = 1L;
    }
    static abstract value class E implements Serializable {
        private static final long serialVersionUID = 1L;
        protected Object writeReplace() { return null; }
    }
    static value class F extends E {
        private static final long serialVersionUID = 1L;
    }
    static class G extends Number {
        private static final long serialVersionUID = 1L;
        public int intValue() { return 0; }
        public long longValue() { return 0; }
        public float floatValue() { return 0; }
        public double doubleValue() { return 0; }
    }
    value record R(int a) implements Serializable {}
}
