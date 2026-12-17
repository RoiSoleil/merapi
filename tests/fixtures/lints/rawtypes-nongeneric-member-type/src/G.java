class G<X> {
    class I {
        class J {
        }

        class IG2<Z> {
        }
    }

    static class S {
        class SI {
        }

        static class SSI {
        }
    }

    I inScope;
    I.J inScopeNested;
    I.IG2<Integer> parameterizedMember;
    G<X>.I explicit;
    G<X>.I.J explicitNested;
    S.SI staticNestedInner;
    S.SSI staticNestedStatic;
}

class Use {
    G<String>.I a;
    G<String>.I.J b;
    G.S.SI c;
    G.S.SSI d;
}
