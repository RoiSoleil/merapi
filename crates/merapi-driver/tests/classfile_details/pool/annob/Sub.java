package pool.annob;

import pool.annoa.Base;
import pool.annoa.TA;

public class Sub extends Base {
    class Inner {
        String m(Sub s) {
            return (@TA String) s.PC;
        }

        String n(Sub s) {
            return (@TA String) s.PSC;
        }
    }
}
