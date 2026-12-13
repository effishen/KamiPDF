// Offline detached CMS. Verify the signed byte ranges against a separate certificate.
// Trust decisions, timestamps and revocation checks are outside this verifier.
use anyhow::{Context, Result, ensure};
use cms::{
    cert::{CertificateChoices, IssuerAndSerialNumber},
    content_info::{CmsVersion, ContentInfo},
    signed_data::{
        CertificateSet, EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo,
        SignerInfos,
    },
};
use der::{
    Any, Decode, DecodePem, Encode,
    asn1::{ObjectIdentifier, OctetString, SetOfVec},
};
use lopdf::{Document, Object, dictionary};
use p256::{
    ecdsa::{
        Signature, SigningKey, VerifyingKey,
        signature::{DigestSigner, DigestVerifier},
    },
    pkcs8::{DecodePrivateKey, DecodePublicKey},
};
use sha2::{Digest, Sha256};
use std::{path::Path, time::SystemTime};
use x509_cert::{Certificate, ext::pkix::KeyUsage, spki::AlgorithmIdentifierOwned};
use zeroize::Zeroizing;
const DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
const SIGNED: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
const SHA: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const EC: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
const CAP: usize = 16384;
fn alg(oid: ObjectIdentifier) -> AlgorithmIdentifierOwned {
    AlgorithmIdentifierOwned {
        oid,
        parameters: None,
    }
}
fn single<T: der::DerOrd>(item: T) -> der::Result<SetOfVec<T>> {
    let mut set = SetOfVec::new();
    set.insert(item)?;
    Ok(set)
}
fn identifier(cert: &Certificate) -> SignerIdentifier {
    SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: cert.tbs_certificate.issuer.clone(),
        serial_number: cert.tbs_certificate.serial_number.clone(),
    })
}
fn cms(cert: &Certificate, key: &SigningKey, hash: Sha256) -> Result<Vec<u8>> {
    let signature: Signature = key.try_sign_digest(hash)?;
    let signer = SignerInfo {
        version: CmsVersion::V1,
        sid: identifier(cert),
        digest_alg: alg(SHA),
        signed_attrs: None,
        signature_algorithm: alg(EC),
        signature: OctetString::new(signature.to_der().as_bytes())?,
        unsigned_attrs: None,
    };
    let data = SignedData {
        version: CmsVersion::V1,
        digest_algorithms: single(alg(SHA))?,
        encap_content_info: EncapsulatedContentInfo {
            econtent_type: DATA,
            econtent: None,
        },
        certificates: Some(CertificateSet(single(CertificateChoices::Certificate(
            cert.clone(),
        ))?)),
        crls: None,
        signer_infos: SignerInfos(single(signer)?),
    };
    Ok(ContentInfo {
        content_type: SIGNED,
        content: Any::encode_from(&data)?,
    }
    .to_der()?)
}
fn cert(path: &Path) -> Result<Certificate> {
    ensure!(
        path.is_file() && path.metadata()?.len() <= 100000,
        "Choose a certificate file under 100 KB."
    );
    let input = std::fs::read(path)?;
    let c = Certificate::from_pem(&input)
        .or_else(|_| Certificate::from_der(&input))
        .context("Select a single PEM or DER X.509 certificate.")?;
    let now = SystemTime::now();
    let validity = c.tbs_certificate.validity;
    ensure!(
        now >= validity.not_before.to_system_time() && now <= validity.not_after.to_system_time(),
        "The certificate is outside its validity period."
    );
    if let Some((_, usage)) = c.tbs_certificate.get::<KeyUsage>()? {
        ensure!(
            usage.digital_signature() || usage.non_repudiation(),
            "The certificate does not permit signatures."
        );
    }
    Ok(c)
}
fn public(c: &Certificate) -> Result<VerifyingKey> {
    VerifyingKey::from_public_key_der(&c.tbs_certificate.subject_public_key_info.to_der()?)
        .context("Use a P-256 certificate.")
}
fn unique(data: &[u8], pattern: &[u8]) -> Result<usize> {
    let mut hits = data
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, w)| *w == pattern);
    let pos = hits.next().context("Missing signature marker.")?.0;
    ensure!(hits.next().is_none(), "Ambiguous signature marker.");
    Ok(pos)
}
fn digest(data: &[u8], start: usize, end: usize) -> Sha256 {
    Sha256::new()
        .chain_update(&data[..start])
        .chain_update(&data[end..])
}
pub fn sign(input: &[u8], certificate: &Path, key_path: &Path, password: &str) -> Result<Vec<u8>> {
    let c = cert(certificate)?;
    ensure!(
        key_path.is_file() && key_path.metadata()?.len() <= 100000,
        "Select a PKCS#8 PEM private key."
    );
    let pem = Zeroizing::new(std::fs::read_to_string(key_path)?);
    let key = if password.is_empty() {
        SigningKey::from_pkcs8_pem(&pem)
    } else {
        SigningKey::from_pkcs8_encrypted_pem(&pem, password)
    }
    .context("Check the PKCS#8 P-256 key and password.")?;
    ensure!(
        *key.verifying_key() == public(&c)?,
        "The private key and certificate do not match."
    );
    let mut doc = Document::load_mem(input)?;
    ensure!(
        !doc.is_encrypted()
            && !doc.objects.values().any(|o| o
                .as_dict()
                .is_ok_and(|d| d.has(b"ByteRange") || d.has_type(b"Sig"))),
        "Use an unsigned, unlocked copy."
    );
    let page = doc.page_iter().next().context("Missing page.")?;
    let mut form = doc
        .catalog()?
        .get_deref(b"AcroForm", &doc)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    ensure!(!form.has(b"XFA"), "XFA forms are not supported.");
    let mut fields = form
        .get_deref(b"Fields", &doc)
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default();
    let mut annots = doc
        .get_dictionary(page)?
        .get_deref(b"Annots", &doc)
        .and_then(Object::as_array)
        .cloned()
        .unwrap_or_default();
    let now = der::DateTime::from_system_time(SystemTime::now())?;
    let date = format!(
        "D:{:04}{:02}{:02}{:02}{:02}{:02}Z",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minutes(),
        now.seconds()
    );
    let sig=doc.add_object(dictionary!{"Type"=>"Sig","M"=>Object::string_literal(date),"Filter"=>"Adobe.PPKLite","SubFilter"=>"adbe.pkcs7.detached",
        "ByteRange"=>vec![0.into(),1_111_111_111i64.into(),2_222_222_222i64.into(),3_333_333_333i64.into()],
        "Contents"=>Object::String(vec![0;CAP],lopdf::StringFormat::Hexadecimal)});
    let widget=doc.add_object(dictionary!{"Type"=>"Annot","Subtype"=>"Widget","FT"=>"Sig","V"=>sig,"F"=>132,
        "T"=>lopdf::text_string(&format!("KamiPDF-{sig_id}",sig_id=sig.0)),"P"=>page,"Rect"=>vec![0.into(),0.into(),0.into(),0.into()]});
    annots.push(widget.into());
    fields.push(widget.into());
    form.set("Fields", fields);
    form.set("SigFlags", 3);
    doc.get_dictionary_mut(page)?.set("Annots", annots);
    let form = doc.add_object(form);
    doc.catalog_mut()?.set("AcroForm", form);
    let mut data = vec![];
    doc.save_to(&mut data)?;
    let marker = b"0 1111111111 2222222222 3333333333";
    let pos = unique(&data, marker)?;
    let start = data[pos + marker.len()..]
        .iter()
        .position(|c| *c == b'<')
        .context("Missing signature space.")?
        + pos
        + marker.len();
    let end = start + 2 * CAP + 2;
    ensure!(
        end < data.len()
            && data[end - 1] == b'>'
            && data[start + 1..end - 1].iter().all(|v| *v == b'0'),
        "Invalid signature space."
    );
    let range = format!("0 {start:10} {end:10} {:10}", data.len() - end);
    ensure!(range.len() == marker.len(), "PDF too large.");
    data[pos..pos + marker.len()].copy_from_slice(range.as_bytes());
    let content = cms(&c, &key, digest(&data, start, end))?;
    ensure!(content.len() <= CAP, "Certificate too large.");
    let alphabet = b"0123456789ABCDEF";
    for (pair, x) in data[start + 1..end - 1].chunks_exact_mut(2).zip(content) {
        pair[0] = alphabet[(x >> 4) as usize];
        pair[1] = alphabet[(x & 15) as usize];
    }
    check(&data, &c)?;
    Ok(data)
}
pub fn verify(data: &[u8], certificate: &Path) -> Result<String> {
    let c = cert(certificate)?;
    check(data, &c)?;
    Ok(format!(
        "The PDF signature matches the selected certificate.\n\nSubject\n{}\n\nCertificate SHA-256\n{:x}\n\nThe certificate chain, revocation and signing time were not checked. Confirm the fingerprint with the signer.",
        c.tbs_certificate.subject,
        Sha256::digest(c.to_der()?)
    ))
}
fn check(data: &[u8], c: &Certificate) -> Result<()> {
    let doc = Document::load_mem(data)?;
    let mut fields = doc
        .catalog()?
        .get_deref(b"AcroForm", &doc)?
        .as_dict()?
        .get_deref(b"Fields", &doc)?
        .as_array()?
        .iter()
        .filter_map(|o| doc.dereference(o).ok()?.1.as_dict().ok())
        .filter(|d| d.get(b"FT").and_then(Object::as_name).ok() == Some(b"Sig") && d.has(b"V"));
    let sig = fields
        .next()
        .context("No supported signature field.")?
        .get_deref(b"V", &doc)?
        .as_dict()?;
    ensure!(
        fields.next().is_none()
            && sig.has_type(b"Sig")
            && sig.get(b"SubFilter")?.as_name()? == b"adbe.pkcs7.detached",
        "Select a PDF with a single detached CMS signature."
    );
    let bounds = sig.get(b"ByteRange")?.as_array()?;
    ensure!(
        bounds.len() == 4 && bounds[0].as_i64()? == 0,
        "Invalid byte range."
    );
    let start = usize::try_from(bounds[1].as_i64()?)?;
    let end = usize::try_from(bounds[2].as_i64()?)?;
    let tail = usize::try_from(bounds[3].as_i64()?)?;
    ensure!(
        start > 0
            && end < data.len()
            && end.saturating_sub(start) > 2
            && data.len() - end == tail
            && data[start] == b'<'
            && data[end - 1] == b'>',
        "The signature does not cover the complete PDF."
    );
    let raw = sig.get(b"Contents")?.as_str()?;
    ensure!(
        raw.len() <= 1_000_000
            && end - start == raw.len() * 2 + 2
            && data[..start]
                .iter()
                .rev()
                .skip_while(|b| b.is_ascii_whitespace())
                .take(9)
                .copied()
                .eq(b"/Contents".iter().rev().copied()),
        "Invalid signature location."
    );
    let hex = |b: u8| (b as char).to_digit(16);
    for (s, x) in data[start + 1..end - 1].chunks_exact(2).zip(raw) {
        ensure!(
            hex(s[0]) == Some((*x >> 4) as u32) && hex(s[1]) == Some((*x & 15) as u32),
            "Signature contents do not match."
        );
    }
    let mut decoder = der::SliceReader::new(raw)?;
    let ci = ContentInfo::decode(&mut decoder)?;
    let rest = &raw[usize::try_from(der::Reader::position(&decoder))?..];
    ensure!(
        rest.iter().all(|v| *v == 0) && ci.content_type == SIGNED,
        "Invalid CMS data."
    );
    let sd: SignedData = ci.content.decode_as()?;
    let set = sd.certificates.context("Certificate missing.")?;
    ensure!(
        set.0.len() == 1 && set.0.get(0) == Some(&CertificateChoices::Certificate(c.clone())),
        "The certificate does not match."
    );
    let info = sd.signer_infos.0.get(0).context("No signer.")?;
    ensure!(
        sd.signer_infos.0.len() == 1
            && sd.encap_content_info.econtent_type == DATA
            && sd.encap_content_info.econtent.is_none()
            && info.digest_alg.oid == SHA
            && info.signature_algorithm.oid == EC
            && info.sid == identifier(c)
            && info.unsigned_attrs.is_none()
            && info.signed_attrs.is_none(),
        "Unsupported CMS profile. Check with another PDF reader."
    );
    let sig = Signature::from_der(info.signature.as_bytes())?;
    public(c)?
        .verify_digest(digest(data, start, end), &sig)
        .context("Signature mismatch. Check the document and certificate.")
}
