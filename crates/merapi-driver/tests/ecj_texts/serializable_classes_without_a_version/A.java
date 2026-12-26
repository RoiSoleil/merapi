import java.io.Externalizable;
import java.io.IOException;
import java.io.ObjectInput;
import java.io.ObjectInputStream;
import java.io.ObjectOutput;
import java.io.ObjectOutputStream;
import java.io.ObjectStreamException;
import java.io.Serializable;

class A implements Externalizable {
    public void writeExternal(ObjectOutput o) {
    }

    public void readExternal(ObjectInput o) {
    }
}

class Replaced implements Serializable {
    Object writeReplace() throws ObjectStreamException {
        return null;
    }
}

class ReplacedWithoutException implements Serializable {
    Object writeReplace() {
        return null;
    }
}

class Streams implements Serializable {
    private void writeObject(ObjectOutputStream o) throws IOException {
    }

    private void readObject(ObjectInputStream o) throws IOException {
    }
}

class OtherExceptions implements Serializable {
    private void writeObject(ObjectOutputStream o) throws IOException {
    }

    private void readObject(ObjectInputStream o) throws IOException, ClassNotFoundException {
    }
}

class NotLong implements Serializable {
    static final int serialVersionUID = 1;
}

class NotFinal implements Serializable {
    static long serialVersionUID;
}

class Versioned implements Serializable {
    static final long serialVersionUID = 1;
}
